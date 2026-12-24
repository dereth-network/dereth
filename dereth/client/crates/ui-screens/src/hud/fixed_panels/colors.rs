//! The fixed panels' colors: bronze slots and numbers, a brown chat, a green scroll bar.
//!
//! The pictures are the ones every interface draws, shown through a table of colors made for each
//! kind of picture ([`Shades`]).

use dereth_primitives::DataId;
use dereth_ui::region::{Middle, Shades, SurfaceOp};

type Table = [[u8; 3]; 9];

/// The equipment slots.
#[rustfmt::skip]
static GOLD: Table = [
    [0, 0, 0], [24, 19, 10], [65, 51, 27], [92, 73, 38], [122, 96, 49],
    [150, 121, 67], [190, 165, 115], [205, 180, 133], [223, 204, 171],
];

/// The frame round the weapon, shield and ammunition slots.
#[rustfmt::skip]
static COPPER: Table = [
    [0, 0, 0], [7, 2, 1], [41, 18, 4], [74, 38, 13], [93, 56, 30],
    [118, 79, 52], [139, 98, 69], [171, 128, 99], [205, 162, 131],
];

/// What is inside it.
#[rustfmt::skip]
static ORANGE: Table = [
    [0, 0, 0], [43, 18, 2], [79, 37, 6], [121, 52, 4], [161, 71, 8],
    [194, 85, 11], [221, 96, 12], [246, 106, 14], [255, 115, 16],
];

/// The shirt and trousers slots.
#[rustfmt::skip]
static GRAY: Table = [
    [0, 0, 0], [24, 25, 25], [51, 51, 52], [66, 69, 76], [88, 92, 99],
    [107, 112, 121], [139, 144, 152], [168, 174, 180], [199, 205, 210],
];

/// The frame round the aetheria slots, whose middles keep their own colors.
#[rustfmt::skip]
static FRAME: Table = [
    [3, 0, 2], [21, 17, 13], [51, 42, 24], [86, 69, 36], [118, 93, 48],
    [150, 118, 61], [179, 147, 87], [205, 179, 131], [231, 212, 178],
];

/// The hotbar's numbers.
#[rustfmt::skip]
static NUMBERS: Table = [
    [0, 0, 0], [29, 12, 7], [63, 36, 18], [89, 62, 30], [112, 80, 48],
    [133, 98, 66], [152, 119, 86], [171, 145, 113], [195, 173, 146],
];

/// The ground of the chat.
#[rustfmt::skip]
static CHAT: Table = [
    [8, 6, 4], [56, 45, 24], [102, 84, 44], [146, 121, 63], [190, 157, 81],
    [233, 193, 100], [255, 228, 118], [255, 255, 136], [255, 255, 155],
];

/// The scroll bar.
#[rustfmt::skip]
static BAR: Table = [
    [0, 5, 0], [14, 29, 3], [37, 54, 10], [55, 81, 14], [81, 107, 21],
    [114, 136, 24], [147, 166, 26], [173, 194, 29], [199, 222, 32],
];

/// The stone of the spell research page.
#[rustfmt::skip]
static STONE: Table = [
    [0, 0, 0], [67, 55, 41], [151, 125, 92], [217, 192, 161], [255, 255, 235],
    [255, 255, 255], [255, 255, 255], [255, 255, 255], [255, 255, 255],
];

/// How the fixed panels draw one of the interface's pictures, when not as it is.
#[must_use]
pub fn recolor(picture: DataId) -> Option<SurfaceOp> {
    let mut middle = None;
    let table = match picture.0 {
        0x0600_0F5E | 0x0600_0F66 | 0x0600_0F6C => {
            middle = Some(Middle {
                frame: 4,
                table: Some(&ORANGE),
            });
            &COPPER
        }
        0x0600_0F5A | 0x0600_0F5D | 0x0600_0F68 | 0x0600_0F6A | 0x0600_0F6B | 0x0600_6A6C
        | 0x0600_6D79 | 0x0600_6D7B | 0x0600_6D7D | 0x0600_6D7F | 0x0600_6D81 | 0x0600_6D83
        | 0x0600_6D85 | 0x0600_6D87 | 0x0600_6D89 | 0x0600_708F => &GOLD,
        0x0600_32C4 | 0x0600_32C5 => &GRAY,
        0x0600_6BEF..=0x0600_6BF1 => {
            middle = Some(Middle {
                frame: 5,
                table: None,
            });
            &FRAME
        }
        0x0600_10F9..=0x0600_1102 => &NUMBERS,
        0x0600_1115 | 0x0600_5DDB => &CHAT,
        0x0600_4C63..=0x0600_4C65 | 0x0600_4C83..=0x0600_4C85 => &BAR,
        0x0600_2722 => &STONE,
        _ => return None,
    };
    // The worn armor, jewelry and clothing slots: what they picture reaches their frame.
    let filled = matches!(
        picture.0,
        0x0600_0F5A
            | 0x0600_0F5D
            | 0x0600_0F68
            | 0x0600_0F6A
            | 0x0600_0F6B
            | 0x0600_32C4
            | 0x0600_32C5
    )
    .then_some(4);
    Some(SurfaceOp::Shades(Shades {
        table,
        middle,
        filled,
    }))
}
