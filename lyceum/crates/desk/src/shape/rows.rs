//! What the rows of a thing say of how it looks: its own, and those of what it always wears.

use dereth_rules::appearance::{id, Look, OwnChanges, Properties, Wield};
use lyceum_annals::{ItemId, Read, State, Val, View};
use lyceum_foundry::dresser::Question;

use crate::thing::value;

/// The fields a look is read from, by the number of the property each is.
type Fields = &'static [(u32, &'static str)];
const WHOLE: Fields = &[
    (id::ITEM_TYPE, "int.ItemType"),
    (id::PALETTE_TEMPLATE, "int.PaletteTemplate"),
    (id::CLOTHING_PRIORITY, "int.ClothingPriority"),
    (id::VALID_LOCATIONS, "int.ValidLocations"),
    (id::ARMOR_LEVEL, "int.ArmorLevel"),
    (id::GENDER, "int.Gender"),
    (id::HERITAGE, "int.HeritageGroup"),
    (id::HAIR_STYLE, "int.Hairstyle"),
];
const REAL: Fields = &[
    (id::SHADE, "float.Shade"),
    (id::DEFAULT_SCALE, "float.DefaultScale"),
];
const RECORDS: Fields = &[
    (id::SETUP, "did.Setup"),
    (id::PALETTE_BASE, "did.PaletteBase"),
    (id::CLOTHING_BASE, "did.ClothingBase"),
    (id::EYES_TEXTURE, "did.EyesTexture"),
    (id::NOSE_TEXTURE, "did.NoseTexture"),
    (id::MOUTH_TEXTURE, "did.MouthTexture"),
    (id::DEFAULT_EYES_TEXTURE, "did.DefaultEyesTexture"),
    (id::DEFAULT_NOSE_TEXTURE, "did.DefaultNoseTexture"),
    (id::DEFAULT_MOUTH_TEXTURE, "did.DefaultMouthTexture"),
    (id::HAIR_PALETTE, "did.HairPalette"),
    (id::EYES_PALETTE, "did.EyesPalette"),
    (id::SKIN_PALETTE, "did.SkinPalette"),
    (id::HEAD_OBJECT, "did.HeadObject"),
];
const YES_NO: Fields = &[(id::TOP_LAYER_PRIORITY, "bool.TopLayerPriority")];
const TEXTS: Fields = &[
    (id::SEX, "string.Sex"),
    (id::HERITAGE_NAME, "string.HeritageGroup"),
];
/// The table a body moves by, when it isn't its setup's own.
const MOTIONS: &str = "did.MotionTable";

/// Where a list of what a thing is made with puts each: in its hands or on it, and only by chance.
const WIELDED: u32 = 2;
const TREASURE: u32 = 8;

/// How a thing looks, as its rows say it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rows {
    /// The look, and what is always wielded with it.
    pub of: Question,
    pub scale: f32,
    pub motions: Option<u32>,
}

/// The fields of a thing of some kind that stands as a state, as a look reads them.
struct Of<'a>(&'a View<'a>, &'a State, u8);

impl Of<'_> {
    fn field(&self, fields: Fields, id: u32) -> Option<Val<'_>> {
        let name = fields.iter().find(|f| f.0 == id)?.1;
        value(self.0, self.1, name)
    }

    /// Its type, which a row says by its name.
    fn sort(&self) -> u32 {
        let v = value(self.0, self.1, "type");
        let types = &self.0.annals.schema.meaning;
        let types = types.enums_of(self.2, "type").next().map(|t| t.1);
        let said = v.and_then(|v| v.int().or_else(|| types?.value(v.str()?)));
        said.map_or(0, bits)
    }
}

/// The 32 bits of `v`, whatever its sign.
fn bits(v: i64) -> u32 {
    // LINT-OK: a row's number is of 32 bits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let v = v as u32;
    v
}

fn signed(v: i64) -> i32 {
    i32::from_ne_bytes(bits(v).to_ne_bytes())
}

/// LINT-OK: a look is worked out in small numbers.
#[allow(clippy::cast_possible_truncation)]
fn small(v: f64) -> f32 {
    v as f32
}

impl Properties for Of<'_> {
    fn int(&self, id: u32) -> Option<i32> {
        self.field(WHOLE, id)?.int().map(signed)
    }

    fn float(&self, id: u32) -> Option<f64> {
        self.field(REAL, id)?.number()
    }

    fn data_id(&self, id: u32) -> Option<u32> {
        self.field(RECORDS, id)?.int().map(bits)
    }

    fn bool(&self, id: u32) -> Option<bool> {
        match self.field(YES_NO, id)? {
            Val::Bool(b) => Some(b),
            v => v.int().map(|v| v != 0),
        }
    }

    fn string(&self, id: u32) -> Option<String> {
        self.field(TEXTS, id)?.str().map(str::to_owned)
    }
}

/// The parts called `names` of every entry of the list `list`, 0 for what one doesn't say.
fn entries<const N: usize>(of: &Of<'_>, list: &str, names: [&str; N]) -> Vec<[u32; N]> {
    let list = value(of.0, of.1, list).and_then(Val::list);
    let entries = list.into_iter().flat_map(|l| l.iter());
    let parts = entries.filter_map(Val::table).map(|t| {
        names.map(|n| {
            let v = t.get(n).and_then(Val::int);
            v.map_or(0, bits)
        })
    });
    parts.collect()
}

/// What it says of its own parts, textures and palettes.
fn own(of: &Of<'_>) -> OwnChanges {
    let byte = |v: u32| v.to_le_bytes()[0];
    let half = |v: u32| {
        let [a, b, ..] = v.to_le_bytes();
        u16::from_le_bytes([a, b])
    };
    let parts = entries(of, "anim_part", ["index", "animation_id"]).into_iter();
    let textures = entries(of, "texture_map", ["index", "old_id", "new_id"]).into_iter();
    let palettes = entries(of, "palette", ["sub_palette_id", "offset", "length"]).into_iter();
    OwnChanges {
        parts: parts.map(|[i, id]| (byte(i), id)).collect(),
        textures: textures.map(|[i, a, b]| (byte(i), a, b)).collect(),
        palettes: palettes.map(|[id, a, b]| (id, half(a), half(b))).collect(),
    }
}

/// What the thing of `of` always has on or in its hands in the month at `at`, as each is made for it;
/// not what it has by chance.
fn wields(of: &Of<'_>, kind: u8, at: usize) -> Vec<Wield> {
    let view = of.0;
    let list = value(view, of.1, "create_list").and_then(Val::list);
    let entries = list.into_iter().flat_map(|l| l.iter());
    let one = |v: Val<'_>| {
        let t = v.table()?;
        let whole = |name| t.get(name).and_then(Val::int).unwrap_or(0);
        let to = bits(whole("destination_type"));
        let shade = small(t.get("shade").and_then(Val::number).unwrap_or(0.0));
        let treasure = to & TREASURE != 0;
        if to & WIELDED == 0 || (treasure && shade != 0.0) {
            return None;
        }
        let name = (view.annals.schema).numbered(kind, whole("weenie_class_id"))?;
        let state = view.state(view.find_item(kind, &name)?, at);
        let item = Of(view, &state, kind);
        let made = Wield::of(item.sort(), &item);
        let made = made.made(signed(whole("palette")), shade, treasure);
        state.present.then_some(made)
    };
    entries.filter_map(one).collect()
}

/// What the thing of the kind `kind` that stands as `state` has on or in its hands in the month at
/// `at`, also by chance, and has a look: each once, in the list's order.
pub(crate) fn worn(view: &View<'_>, (kind, state): (u8, &State), at: usize) -> Vec<ItemId> {
    let list = value(view, state, "create_list").and_then(Val::list);
    let entries = list.into_iter().flat_map(|l| l.iter());
    let mut out = Vec::new();
    for t in entries.filter_map(Val::table) {
        let whole = |name| t.get(name).and_then(Val::int).unwrap_or(0);
        if bits(whole("destination_type")) & WIELDED == 0 {
            continue;
        }
        let name = (view.annals.schema).numbered(kind, whole("weenie_class_id"));
        let item = name.and_then(|n| view.find_item(kind, &n));
        let Some(item) = item.filter(|i| !out.contains(i)) else {
            continue;
        };
        let state = view.state(item, at);
        let look = value(view, &state, "did.ClothingBase").and_then(Val::int);
        if state.present && look.is_some_and(|l| l != 0) {
            out.push(item);
        }
    }
    out
}

impl Rows {
    /// How what stands as `state` looks, a thing of the kind `kind`, with what the world has in the
    /// month at `at`.
    pub fn read(view: &View<'_>, (kind, state): (u8, &State), at: usize) -> Self {
        let of = Of(view, state, kind);
        let look = Look::of(of.sort(), &of, own(&of));
        let wields = match look.is_creature() {
            true => wields(&of, kind, at),
            false => Vec::new(),
        };
        let motions = value(view, state, MOTIONS).and_then(Val::int);
        Self {
            scale: of.float(id::DEFAULT_SCALE).map_or(1.0, small),
            motions: motions.map(bits),
            of: Question { look, wields },
        }
    }
}

#[cfg(test)]
mod tests {
    use lyceum_annals::repository::lineage;
    use lyceum_annals::{Annals, Read, Schema, State, View, Work};

    use super::{worn, Rows};

    const SCHEMA: &str = r#"{
      "rows": { "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
        "fields": { "class": "int", "type": { "name": "Sort" } },
        "maps": { "int": { "key": { "property": "int" }, "value": "int" },
                  "float": { "key": { "property": "float" }, "value": "float" },
                  "did": { "key": { "property": "did" }, "value": "hex" } },
        "lists": {
          "anim_part": { "fields": { "index": "int", "animation_id": "hex" } },
          "create_list": { "fields": { "destination_type": "int", "weenie_class_id": "int",
                                       "palette": "int", "shade": "float" } } } } },
      "properties": {
        "int": { "1": "ItemType", "3": "PaletteTemplate", "4": "ClothingPriority", "9": "ValidLocations" },
        "float": { "12": "Shade", "39": "DefaultScale" },
        "did": { "1": "Setup", "2": "MotionTable", "7": "ClothingBase" } },
      "enums": { "Sort": { "2": "Clothing", "6": "Sword", "10": "Creature" } },
      "meanings": { "thing": [ { "path": "type", "enum": "Sort" } ] }
    }"#;

    /// A guard in a coat, with another only in the pack and a third by chance; and a coat that
    /// would have the guard's coat on.
    const ROWS: &str = r#"
[[thing]]
class = 1
type = "Creature"
did.Setup = 0x02000001
did.MotionTable = 0x09000001
float.DefaultScale = 1.5
anim_part = [{ index = 3, animation_id = 0x01000009 }]
create_list = [
  { destination_type = 2, weenie_class_id = 2, palette = 7, shade = 0.5 },
  { destination_type = 1, weenie_class_id = 3 },
  { destination_type = 10, weenie_class_id = 3, shade = 0.25 },
  { destination_type = 2, weenie_class_id = 99 },
]
[[thing]]
class = 2
type = "Clothing"
did.Setup = 0x02000002
did.ClothingBase = 0x10000002
int.ItemType = 4
int.PaletteTemplate = 3
int.ClothingPriority = 8
int.ValidLocations = 512
create_list = [{ destination_type = 2, weenie_class_id = 2 }]
[[thing]]
class = 3
type = "Clothing"
did.ClothingBase = 0x10000003
int.ItemType = 4
int.ClothingPriority = 16
int.ValidLocations = 1024
"#;

    fn read(class: i64) -> Rows {
        in_world(class, |view, of| Rows::read(view, of, 0))
    }

    fn in_world<T>(class: i64, read: impl Fn(&View<'_>, (u8, &State)) -> T) -> T {
        let name = format!(
            "lyceum-look-rows-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(dir.join("base")).unwrap();
        let world = "format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = []\n";
        let pack = "name = \"base\"\nformat_version = 1\n";
        for (file, text) in [
            ("world.toml", world),
            ("base/pack.toml", pack),
            ("base/rows.toml", ROWS),
        ] {
            std::fs::write(dir.join(file), text).unwrap();
        }
        let schema = Schema::of_text(SCHEMA).unwrap();
        let lineage = lineage(&dir.join("world.toml")).unwrap();
        let annals = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(annals.problems.is_empty(), "{:?}", annals.problems);
        let work = Work::default();
        let view = work.over(&annals);
        let kind = annals.schema.kind("thing").unwrap();
        let item = view.item(&format!("thing {class}")).unwrap();
        read(&view, (kind, &view.state(item, 0)))
    }

    #[test]
    fn a_creature_looks_as_its_own_rows_and_what_it_always_wears_say() {
        let guard = read(1);
        assert!(guard.of.look.is_creature());
        assert_eq!(guard.of.look.setup, Some(0x0200_0001));
        assert_eq!((guard.scale, guard.motions), (1.5, Some(0x0900_0001)));
        assert_eq!(guard.of.look.own.parts, [(3, 0x0100_0009)]);
        // The coat that is always worn, and neither the one carried nor the one by chance.
        let worn: Vec<_> = guard.of.wields.iter().map(|w| w.clothing_base).collect();
        assert_eq!(worn, [Some(0x1000_0002)]);
        // In the color it is given there, and not in its own.
        assert_eq!(guard.of.wields[0].row.map(|r| r.palette), Some(7));
    }

    #[test]
    fn what_has_a_look_of_all_it_wears_is_listed_once_also_by_chance() {
        in_world(1, |view, of| {
            let want = ["thing 2", "thing 3"].map(|n| view.item(n).unwrap());
            assert_eq!(worn(view, of, 0), want);
        });
    }

    #[test]
    fn a_thing_that_is_no_creature_wears_nothing() {
        let coat = read(2);
        assert!(!coat.of.look.is_creature() && coat.of.wields.is_empty());
        assert_eq!(coat.of.look.clothing_base, Some(0x1000_0002));
        assert_eq!(coat.of.look.palette_template, Some(3));
        assert_eq!((coat.scale, coat.motions), (1.0, None));
    }
}
