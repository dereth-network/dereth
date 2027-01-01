//! What the weenie editor reads of a weenie's look is what one pass over its SQL keeps of it for
//! the World view: both ask the server's tools for the same look.

use std::collections::BTreeMap;

use lyceum_editor::look::{look_of, wields_of};
use lyceum_foundry::content::SqlDoc;
use lyceum_foundry::looks;
use lyceum_foundry::sql_ids::{weenie_facts, WeenieFacts};

/// A shirt and an apron, and a hand axe, which is held.
const PIECES: [(&str, &str); 3] = [
    (
        "124",
        "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)
VALUES (124, 'shirt', 2, '2005-02-09 10:00:00');
INSERT INTO `weenie_properties_int` (`object_Id`, `type`, `value`)
VALUES (124, 1, 4), (124, 3, 4), (124, 9, 6), (124, 4, 8), (124, 28, 0);
INSERT INTO `weenie_properties_bool` (`object_Id`, `type`, `value`)
VALUES (124, 123, True);
INSERT INTO `weenie_properties_d_i_d` (`object_Id`, `type`, `value`)
VALUES (124, 1, 0x020001A6), (124, 6, 67108990), (124, 7, 0x1000001D);
INSERT INTO `weenie_properties_float` (`object_Id`, `type`, `value`)
VALUES (124, 12, 0.33);
",
    ),
    (
        "10696",
        "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)
VALUES (10696, 'apron', 2, '2005-02-09 10:00:00');
INSERT INTO `weenie_properties_int` (`object_Id`, `type`, `value`)
VALUES (10696, 1, 4), (10696, 3, 4), (10696, 9, -2147480064), (10696, 4, 7168);
INSERT INTO `weenie_properties_d_i_d` (`object_Id`, `type`, `value`)
VALUES (10696, 1, 0x020001A6), (10696, 7, 0x10000059);
",
    ),
    (
        "303",
        "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)
VALUES (303, 'axe', 6, '2005-02-09 10:00:00');
INSERT INTO `weenie_properties_int` (`object_Id`, `type`, `value`)
VALUES (303, 1, 1), (303, 3, 20), (303, 9, 1048576);
INSERT INTO `weenie_properties_d_i_d` (`object_Id`, `type`, `value`)
VALUES (303, 1, 0x02000127), (303, 7, 0x1000017D);
",
    ),
];

/// A barkeeper with a face, changes of her own, and the pieces above, one by a treasure row.
const BARKEEPER: &str =
    "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`, `last_Modified`)
VALUES (710, 'vendor', 12, '2005-02-09 10:00:00');
INSERT INTO `weenie_properties_int` (`object_Id`, `type`, `value`)
VALUES (710, 3, 14), (710, 113, 2), (710, 188, 1), (710, 9012, 3);
INSERT INTO `weenie_properties_float` (`object_Id`, `type`, `value`)
VALUES (710, 12, 0.5);
INSERT INTO `weenie_properties_string` (`object_Id`, `type`, `value`)
VALUES (710, 3, 'Female'), (710, 4, 'Aluvian');
INSERT INTO `weenie_properties_d_i_d` (`object_Id`, `type`, `value`)
VALUES (710, 1, 0x0200004E), (710, 6, 0x0400007E), (710, 7, 0x10000002), (710, 18, 0x01000010)
     , (710, 12, 0x05000001), (710, 9, 0x05000002), (710, 13, 0x05000003), (710, 10, 0x05000004)
     , (710, 14, 0x05000005), (710, 11, 0x05000006)
     , (710, 15, 0x04000001), (710, 17, 0x04000002), (710, 16, 0x04000003);
INSERT INTO `weenie_properties_palette` (`object_Id`, `sub_Palette_Id`, `offset`, `length`)
VALUES (710, 67109558, 0, 24);
INSERT INTO `weenie_properties_texture_map` (`object_Id`, `index`, `old_Id`, `new_Id`)
VALUES (710, 16, 83886232, 83890685);
INSERT INTO `weenie_properties_anim_part` (`object_Id`, `index`, `animation_Id`)
VALUES (710, 16, 16777295);
INSERT INTO `weenie_properties_create_list` (`object_Id`, `destination_Type`, `weenie_Class_Id`, `stack_Size`, `palette`, `shade`, `try_To_Bond`)
VALUES (710, 2, 124, 0, 7, 0.33, False), (710, 10, 10696, 0, 6, 0, False), (710, 2, 303, 0, 0, 0.0, False);
";

#[test]
fn a_look_is_read_the_same_for_the_preview_and_for_the_world_view() {
    let docs: BTreeMap<&str, SqlDoc> = PIECES.map(|(c, sql)| (c, SqlDoc::parse(sql))).into();
    let kept: BTreeMap<String, WeenieFacts> = PIECES
        .iter()
        .flat_map(|(_, sql)| weenie_facts(sql))
        .collect();
    let doc = SqlDoc::parse(BARKEEPER);
    let own = &weenie_facts(BARKEEPER)["710"];
    let look = look_of(&doc);
    assert_eq!(looks::look(own), look);
    assert_eq!((look.hair_style, look.own.parts.len()), (Some(3), 1));
    let (wields, unknown) = wields_of(&doc, &mut |c: &str| docs.get(c).cloned());
    assert_eq!((wields.len(), unknown), (3, 0));
    assert_eq!(looks::wields(own, &mut |c| kept.get(c)), wields);
    assert_eq!(wields[0].top_layer, Some(true));
    assert!(wields[1].row.is_some_and(|r| r.treasure && r.palette == 6));
}
