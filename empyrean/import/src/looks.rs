//! `empyrean-import looks`: what a server makes of a weenie's look, for a world builder that
//! draws it.
//!
//! ```text
//! empyrean-import looks
//! ```
//!
//! It answers on its standard output what it is asked on its standard input, a JSON object a line
//! each way, until its input ends. It reads no file: the builder sends it each record of the data
//! files a look needs, so both see the same ones, a world's own and unsaved ones among them.
//!
//! It starts with `{"looks": 1}`, this form of the questions and answers. Then, of a line:
//!
//! - **`{"ask": {...}}`**: a look ([`Asked`]): its weenie's type and properties, its own part,
//!   texture and palette changes, and what its create list always wields, in the list's order.
//! - **`{"record": {...}}`**: a record of the data files ([`Sent`]): its id, the builder's stamp
//!   for it, which files' layout it has (`modern`, or `classic` for the files before Throne of
//!   Destiny), and its bytes in base64, or none for a record the files don't have. It takes the
//!   place of the one kept by that id.
//!
//! To a look it answers one of:
//!
//! - **`{"needs": {"ask": n, "records": [...]}}`**: the records it lacks. Once it has been sent
//!   each, it goes on with the look by itself.
//! - **`{"answer": {...}}`**: the look worked out ([`Answer`]): what the creature wears, in the
//!   order it puts the pieces on, with the color scheme and shade each shows; the body its
//!   clothing is taken from; the description a server sends; and each record read, with the
//!   stamp it was sent with, so a builder can tell an answer made from a record it has changed.
//!
//! A line it can't read is answered with `{"problem": "..."}`. Shades travel as text, so that
//! each arrives as the number it was.
//!
//! What it makes of a look is [`empyrean_world_db::looks`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, BufRead, Write};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use dereth_assets::material::PaletteSet;
use dereth_assets::motion::ClothingTable;
use dereth_assets::tables::CharGen;
use dereth_assets::{Decode, Setup};
use dereth_primitives::{ContainerEra, DataId};
use dereth_rules::appearance::{Look, LookFiles, OwnChanges, Row, Wield};
use empyrean_world_db::looks::{worked_out, WorkedOut};
use serde::{Deserialize, Serialize};

/// The form of the questions and answers.
const FORM: u32 = 1;

/// The character creation table.
const CHAR_GEN: u32 = 0x0E00_0002;

/// A line of the builder's.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Ask(Box<Asked>),
    Record(Sent),
}

/// A look asked for. A property the weenie doesn't have is left out.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Asked {
    /// The builder's number for the question, which its answer carries.
    ask: u64,
    weenie_type: u32,
    setup: Option<u32>,
    clothing_base: Option<u32>,
    palette_template: Option<i32>,
    shade: Option<Number>,
    palette_base: Option<u32>,
    head: Option<u32>,
    hair_style: Option<i32>,
    heritage: Option<i32>,
    gender: Option<i32>,
    heritage_name: Option<String>,
    sex: Option<String>,
    hair_palette: Option<u32>,
    skin_palette: Option<u32>,
    eyes_palette: Option<u32>,
    /// Each face texture: the setup's own, and the one put over it.
    eyes: (Option<u32>, Option<u32>),
    nose: (Option<u32>, Option<u32>),
    mouth: (Option<u32>, Option<u32>),
    /// `[part, model]`.
    parts: Vec<(u8, u32)>,
    /// `[part, old texture, new texture]`.
    textures: Vec<(u8, u32, u32)>,
    /// `[palette, offset, length]`, the offset and length in eights of a palette's entries.
    palettes: Vec<(u32, u16, u16)>,
    wields: Vec<AskedPiece>,
}

/// A piece the create list wields, as its weenie has it, and the columns of its row.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AskedPiece {
    weenie_type: u32,
    item_type: u32,
    locations: Option<u32>,
    coverage: Option<u32>,
    top_layer: Option<bool>,
    armor_level: Option<i32>,
    setup: Option<u32>,
    clothing_base: Option<u32>,
    palette_template: Option<i32>,
    shade: Option<Number>,
    /// `[palette, shade, treasure]`.
    row: Option<(i32, Number, bool)>,
}

/// A number as text.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Number(f64);

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse()
            .map(Self)
            .map_err(|_| serde::de::Error::custom(format!("{s:?} is no number")))
    }
}

impl Serialize for Number {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&self.0)
    }
}

/// A record of the data files.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sent {
    id: u32,
    stamp: String,
    #[serde(default)]
    layout: Layout,
    /// Its bytes in base64; left out for one the files don't have.
    #[serde(default)]
    bytes: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Layout {
    #[default]
    Modern,
    Classic,
}

/// A line of this program's.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reply<'a> {
    Looks(u32),
    Needs { ask: u64, records: Vec<u32> },
    Answer(Box<Answer<'a>>),
    Problem(String),
}

/// A look worked out.
#[derive(Debug, Serialize)]
struct Answer<'a> {
    ask: u64,
    /// In the order they are put on.
    worn: Vec<Worn>,
    /// The body whose clothing its pieces are taken from where they have none for its own.
    clothed_as: u32,
    /// The color scheme its own clothing look is in; none for a look with no scheme to be in.
    scheme: Option<u32>,
    description: Description,
    /// Each record read, and its stamp.
    read: BTreeMap<u32, &'a str>,
}

/// A piece worn: its place in what was asked, where it is worn, and the colors it shows.
#[derive(Debug, Serialize)]
struct Worn {
    wield: usize,
    location: u32,
    scheme: Option<u32>,
    shade: Number,
}

/// The description as the client receives it, its lists in the order they are sent.
#[derive(Debug, Serialize)]
struct Description {
    palette: u32,
    /// `[palette, offset, length]`, in eights of a palette's entries; a length of 0 is all 256.
    subpalettes: Vec<(u32, u8, u8)>,
    /// `[part, old texture, new texture]`.
    textures: Vec<(u8, u32, u32)>,
    /// `[part, model]`.
    parts: Vec<(u8, u32)>,
}

impl Asked {
    fn look(&self) -> Look {
        Look {
            weenie_type: self.weenie_type,
            setup: self.setup,
            clothing_base: self.clothing_base,
            palette_template: self.palette_template,
            shade: self.shade.map(|n| n.0),
            palette_base: self.palette_base,
            head: self.head,
            hair_style: self.hair_style,
            heritage: self.heritage,
            gender: self.gender,
            heritage_name: self.heritage_name.clone(),
            sex: self.sex.clone(),
            hair_palette: self.hair_palette,
            skin_palette: self.skin_palette,
            eyes_palette: self.eyes_palette,
            eyes: self.eyes,
            nose: self.nose,
            mouth: self.mouth,
            own: OwnChanges {
                parts: self.parts.clone(),
                textures: self.textures.clone(),
                palettes: self.palettes.clone(),
            },
        }
    }

    fn wields(&self) -> Vec<Wield> {
        self.wields.iter().map(AskedPiece::wield).collect()
    }
}

impl AskedPiece {
    fn wield(&self) -> Wield {
        Wield {
            weenie_type: self.weenie_type,
            item_type: self.item_type,
            locations: self.locations,
            coverage: self.coverage,
            top_layer: self.top_layer,
            armor_level: self.armor_level,
            setup: self.setup,
            clothing_base: self.clothing_base,
            palette_template: self.palette_template,
            shade: self.shade.map(|n| n.0),
            #[allow(clippy::cast_possible_truncation)] // the column holds a single
            row: self.row.map(|(palette, shade, treasure)| Row {
                palette,
                shade: shade.0 as f32,
                treasure,
            }),
        }
    }
}

/// What is kept of a record: what a look reads of it.
#[derive(Debug)]
enum What {
    /// None the files have, or one that can't be read.
    Nothing,
    Clothing(Arc<ClothingTable>, Option<u32>),
    Palettes(Vec<u32>),
    Parts(Vec<u32>),
    CharGen(Box<CharGen>),
}

#[derive(Debug)]
struct Kept {
    stamp: String,
    what: What,
}

impl Kept {
    fn of(r: Sent) -> Result<Self, String> {
        let era = match r.layout {
            Layout::Modern => ContainerEra::Modern,
            Layout::Classic => ContainerEra::Classic,
        };
        let id = DataId(r.id);
        let what = match &r.bytes {
            None => What::Nothing,
            Some(b) => {
                let b = STANDARD
                    .decode(b)
                    .map_err(|e| format!("record 0x{:08X}: {e}", r.id))?;
                read(era, id, &b)
            }
        };
        Ok(Self {
            stamp: r.stamp,
            what,
        })
    }
}

/// Record `id`, whose kind its number says.
fn read(era: ContainerEra, id: DataId, b: &[u8]) -> What {
    fn of<T: Decode>(era: ContainerEra, id: DataId, b: &[u8]) -> Option<T> {
        T::decode_payload_in(era, id, b).ok()
    }
    let what = match id.raw() >> 24 {
        0x02 => {
            of::<Setup>(era, id, b).map(|s| What::Parts(s.parts.iter().map(|p| p.raw()).collect()))
        }
        0x0E => of(era, id, b).map(|c| What::CharGen(Box::new(c))),
        0x0F => of::<PaletteSet>(era, id, b)
            .map(|s| What::Palettes(s.palette_ids.iter().map(|p| p.raw()).collect())),
        0x10 => of(era, id, b).map(|t| {
            let order = ClothingTable::palette_template_order(b);
            What::Clothing(Arc::new(t), order.and_then(|o| o.first().copied()))
        }),
        _ => None,
    };
    what.unwrap_or(What::Nothing)
}

/// The records kept, as one look reads them: which it read, and which are missing.
struct Reading<'a> {
    kept: &'a HashMap<u32, Kept>,
    read: RefCell<BTreeMap<u32, &'a str>>,
    lacks: RefCell<BTreeSet<u32>>,
}

impl<'a> Reading<'a> {
    fn of(kept: &'a HashMap<u32, Kept>) -> Self {
        Self {
            kept,
            read: RefCell::default(),
            lacks: RefCell::default(),
        }
    }

    fn get(&self, id: u32) -> Option<&'a What> {
        let Some(k) = self.kept.get(&id) else {
            self.lacks.borrow_mut().insert(id);
            return None;
        };
        self.read.borrow_mut().insert(id, &k.stamp);
        Some(&k.what)
    }

    fn clothing_of(&self, id: u32) -> Option<(&'a Arc<ClothingTable>, Option<u32>)> {
        match self.get(id)? {
            What::Clothing(t, first) => Some((t, *first)),
            _ => None,
        }
    }
}

impl LookFiles for Reading<'_> {
    fn clothing(&self, id: u32) -> Option<Arc<ClothingTable>> {
        self.clothing_of(id).map(|(t, _)| Arc::clone(t))
    }

    fn first_palette_template(&self, id: u32) -> Option<u32> {
        self.clothing_of(id)?.1
    }

    fn palette_set(&self, id: u32) -> Vec<u32> {
        match self.get(id) {
            Some(What::Palettes(p)) => p.clone(),
            _ => Vec::new(),
        }
    }

    fn setup_parts(&self, id: u32) -> Vec<u32> {
        match self.get(id) {
            Some(What::Parts(p)) => p.clone(),
            _ => Vec::new(),
        }
    }

    fn char_gen(&self) -> Option<&CharGen> {
        match self.get(CHAR_GEN)? {
            What::CharGen(c) => Some(c),
            _ => None,
        }
    }
}

/// What is made of `asked` with the records `kept`, or what it lacks of them.
fn reply<'a>(asked: &Asked, kept: &'a HashMap<u32, Kept>) -> Reply<'a> {
    let files = Reading::of(kept);
    let WorkedOut {
        worn,
        clothed_as,
        scheme,
        description: d,
    } = worked_out(&asked.look(), &asked.wields(), &files);
    let lacks = files.lacks.into_inner();
    if !lacks.is_empty() {
        return Reply::Needs {
            ask: asked.ask,
            records: lacks.into_iter().collect(),
        };
    }
    Reply::Answer(Box::new(Answer {
        ask: asked.ask,
        worn: worn
            .iter()
            .map(|w| Worn {
                wield: w.wield,
                location: w.location,
                scheme: w.scheme,
                shade: Number(w.shade),
            })
            .collect(),
        clothed_as,
        scheme,
        description: Description {
            palette: d.palette_id,
            subpalettes: d
                .subpalettes
                .iter()
                .map(|s| (s.sub_id, s.offset, s.num_colors))
                .collect(),
            textures: d
                .texture_changes
                .iter()
                .map(|t| (t.part_index, t.old_tex_id, t.new_tex_id))
                .collect(),
            parts: d
                .anim_part_changes
                .iter()
                .map(|p| (p.part_index, p.part_id))
                .collect(),
        },
        read: files.read.into_inner(),
    }))
}

/// Answers the looks asked on `input` on `output`, until the input ends.
///
/// # Errors
/// The input can't be read, or the output written.
pub fn serve(input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut say = |r: &Reply<'_>| -> io::Result<()> {
        let mut line = serde_json::to_vec(r)?;
        line.push(b'\n');
        output.write_all(&line)?;
        output.flush()
    };
    say(&Reply::Looks(FORM))?;
    let mut kept: HashMap<u32, Kept> = HashMap::new();
    // The look that waits for records, and those it still waits for.
    let mut waits: Option<(Box<Asked>, BTreeSet<u32>)> = None;
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let asked = match serde_json::from_str(&line) {
            Ok(Line::Ask(a)) => a,
            Ok(Line::Record(r)) => {
                let id = r.id;
                match Kept::of(r) {
                    Ok(k) => {
                        kept.insert(id, k);
                    }
                    Err(e) => {
                        say(&Reply::Problem(e))?;
                        continue;
                    }
                }
                let ready = waits
                    .as_mut()
                    .is_some_and(|(_, lacks)| lacks.remove(&id) && lacks.is_empty());
                match waits.take_if(|_| ready) {
                    Some((asked, _)) => asked,
                    None => continue,
                }
            }
            Err(e) => {
                say(&Reply::Problem(e.to_string()))?;
                continue;
            }
        };
        let r = reply(&asked, &kept);
        say(&r)?;
        waits = match r {
            Reply::Needs { records, .. } => Some((asked, records.into_iter().collect())),
            _ => None,
        };
    }
    Ok(())
}

/// Runs `looks` with its arguments (those after `looks`).
///
/// # Errors
/// An argument, of which it takes none; or what [`serve`] fails with.
pub fn run(args: &[String]) -> Result<(), String> {
    if let Some(a) = args.first() {
        return Err(format!("looks: {a} is not an option"));
    }
    let (i, o) = (io::stdin().lock(), io::stdout().lock());
    serve(i, o).map_err(|e| format!("looks: {e}"))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the importer answers a world builder that draws looks)
    use dereth_assets::geometry::SetupOrder;
    use dereth_primitives::shape::Sphere;

    use super::*;

    const BODY: u32 = 0x0200_0001;

    /// Setup [`BODY`] of the parts `parts`, as a record sent with the stamp `stamp`.
    fn body(stamp: &str, parts: &[u32]) -> String {
        let setup = Setup {
            id: DataId(BODY),
            flags: 0,
            parts: parts.iter().map(|p| DataId(*p)).collect(),
            parent_index: None,
            default_scale: None,
            allow_free_heading: false,
            has_physics_bsp: false,
            holding_locations: BTreeMap::new(),
            connection_points: BTreeMap::new(),
            placement_frames: BTreeMap::new(),
            cylspheres: Vec::new(),
            spheres: Vec::new(),
            height: 1.0,
            radius: 1.0,
            step_up_height: 0.0,
            step_down_height: 0.0,
            sorting_sphere: Sphere::default(),
            selection_sphere: Sphere::default(),
            lights: BTreeMap::new(),
            default_anim_id: DataId(0),
            default_script_id: DataId(0),
            default_mtable_id: DataId(0),
            default_stable_id: DataId(0),
            default_phstable_id: DataId(0),
            written_order: SetupOrder::default(),
        };
        let bytes = STANDARD.encode(setup.encode());
        format!(r#"{{"record":{{"id":{BODY},"stamp":"{stamp}","bytes":"{bytes}"}}}}"#)
    }

    /// What is answered to `lines`, after the first line.
    fn answers(lines: &[&str]) -> Vec<serde_json::Value> {
        let mut out = Vec::new();
        serve(lines.join("\n").as_bytes(), &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        let mut out = out.lines().map(|l| serde_json::from_str(l).unwrap());
        assert_eq!(out.next(), Some(serde_json::json!({"looks": 1})));
        out.collect()
    }

    fn asked(n: u32) -> String {
        format!(r#"{{"ask":{{"ask":{n},"weenie_type":10,"setup":{BODY}}}}}"#)
    }

    #[test]
    fn a_look_is_answered_once_the_records_it_lacks_are_sent() {
        let parts: Vec<u32> = (0..3).map(|n| 0x0100_0010 + n).collect();
        let a = answers(&[&asked(7), &body("one", &parts)]);
        assert_eq!(
            a[0],
            serde_json::json!({"needs": {"ask": 7, "records": [BODY]}})
        );
        assert_eq!(a[1]["answer"]["ask"], 7);
        assert_eq!(
            a[1]["answer"]["description"]["parts"],
            serde_json::json!([[0, parts[0]], [1, parts[1]], [2, parts[2]]])
        );
        assert_eq!(a[1]["answer"]["read"][BODY.to_string()], "one");
        assert_eq!(a.len(), 2);
    }

    #[test]
    fn a_record_sent_again_takes_the_place_of_the_one_kept() {
        let (first, second) = (body("one", &[0x0100_0010]), body("two", &[0x0100_0020]));
        let a = answers(&[&first, &asked(1), &asked(2), &second, &asked(3)]);
        let part = |n: usize| a[n]["answer"]["description"]["parts"][0][1].clone();
        assert_eq!((part(0), part(1)), (part(1), 0x0100_0010.into()));
        assert_eq!(part(2), 0x0100_0020);
        assert_eq!(a[2]["answer"]["read"][BODY.to_string()], "two");
    }

    #[test]
    fn a_record_the_files_dont_have_is_asked_for_once() {
        let none = format!(r#"{{"record":{{"id":{BODY},"stamp":"none"}}}}"#);
        let a = answers(&[&asked(1), &none, &asked(2)]);
        assert!(a[0]["needs"].is_object());
        for a in &a[1..] {
            assert_eq!(a["answer"]["description"]["parts"], serde_json::json!([]));
        }
    }

    #[test]
    fn a_line_it_cant_read_is_a_problem_and_the_next_is_answered() {
        let none = format!(r#"{{"record":{{"id":{BODY},"stamp":"none"}}}}"#);
        let a = answers(&["what", r#"{"ask":{"wings":2}}"#, &none, &asked(4)]);
        assert!(a[0]["problem"].is_string() && a[1]["problem"].is_string());
        assert_eq!(a[2]["answer"]["ask"], 4);
    }

    #[test]
    fn a_shade_arrives_as_the_number_it_was() {
        for n in [0.1, 0.33, 2.0 / 3.0, 1.0 - f64::EPSILON, f64::MIN_POSITIVE] {
            let line = format!(r#"{{"ask":{{"shade":"{n}"}}}}"#);
            let Ok(Line::Ask(a)) = serde_json::from_str(&line) else {
                panic!("{line}");
            };
            assert_eq!(a.look().shade.map(f64::to_bits), Some(n.to_bits()));
        }
    }
}
