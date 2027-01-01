//! Behaviour: none (tooling: what Lyceum's pictures show a garment in)
//! A pack's garment can have colors of its own, which its clothing table holds as color scheme 0.
//! Fixture: tables and palette sets made by the test.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_assets::motion::{
    ClothingTable, ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate,
};
use dereth_assets::tables::CharGen;
use dereth_primitives::DataId;
use dereth_rules::appearance::{Look, LookFiles};
use lyceum_foundry::looks::plain;

const BODY: u32 = 0x0200_0001;
const COAT: u32 = 0x1000_0001;
/// A palette set for each color scheme: the number of its one palette is 0x04 for its 0x0F.
const OWN: u32 = 0x0F00_0010;
const DYE: u32 = 0x0F00_0011;

/// The coat, with the color schemes `schemes`.
struct Coat(ClothingTable);

impl Coat {
    fn of(schemes: &[(u32, u32)]) -> Self {
        let scheme = |set: u32| PaletteTemplate {
            icon: DataId(0),
            subpalette_effects: vec![PaletteEffect {
                ranges: vec![PaletteRange {
                    offset: 1280,
                    length: 64,
                }],
                palette_set: DataId(set),
            }],
        };
        let chest = ObjectEffect {
            part_num: 9,
            object_id: DataId(0x0100_0009),
            texture_effects: Vec::new(),
        };
        Self(ClothingTable {
            id: DataId(COAT),
            clothing_base_buckets: 1,
            clothing_bases: BTreeMap::from([(DataId(BODY), vec![chest])]),
            palette_template_buckets: 1,
            palette_templates: schemes.iter().map(|(n, set)| (*n, scheme(*set))).collect(),
        })
    }

    /// The palettes the coat is colored with on that body, in the color `template`: which, from
    /// where and how many, in eights of their entries.
    fn colors(&self, template: Option<i32>) -> Vec<(u32, u32, u32)> {
        let look = Look {
            weenie_type: 1,
            setup: Some(BODY),
            clothing_base: Some(COAT),
            palette_template: template,
            ..Look::default()
        };
        let seen = plain(&look, self);
        assert_eq!(seen.part_changes.len(), 1, "the coat is on in any color");
        let all = seen.subpalettes.iter();
        all.map(|r| (r.palette_set.0, r.offset, r.length)).collect()
    }
}

impl LookFiles for Coat {
    fn clothing(&self, id: u32) -> Option<Arc<ClothingTable>> {
        (id == COAT).then(|| Arc::new(self.0.clone()))
    }
    fn first_palette_template(&self, _: u32) -> Option<u32> {
        self.0.palette_templates.keys().next().copied()
    }
    fn palette_set(&self, id: u32) -> Vec<u32> {
        vec![id - 0x0B00_0000]
    }
    fn setup_parts(&self, _: u32) -> Vec<u32> {
        Vec::new()
    }
    fn char_gen(&self) -> Option<&CharGen> {
        None
    }
}

#[test]
fn a_garment_with_colors_of_its_own_shows_them_until_it_is_dyed() {
    let coat = Coat::of(&[(0, OWN), (84, DYE)]);
    let own = vec![(0x0400_0010, 160, 8)];
    assert_eq!(coat.colors(None), own, "no color named");
    assert_eq!(coat.colors(Some(0)), own, "color 0");
    assert_eq!(coat.colors(Some(84)), vec![(0x0400_0011, 160, 8)], "dyed");
}

#[test]
fn a_garment_without_colors_of_its_own_has_none_until_it_is_dyed() {
    let coat = Coat::of(&[(84, DYE)]);
    assert_eq!(coat.colors(Some(0)), Vec::new());
    assert_eq!(coat.colors(Some(84)), vec![(0x0400_0011, 160, 8)]);
}
