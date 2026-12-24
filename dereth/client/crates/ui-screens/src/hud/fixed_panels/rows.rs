//! Where the fixed panels differ from the floating windows, one row for each window that is in
//! another place, of another size, or drawn with another picture. Places are inside the window's
//! own parent, on the 800 by 600 screen every layout is drawn for.

use super::{frame, page, plain, row, Change::*, Row};
use dereth_ui::layout::EdgeMode::{AnchorEnd as E, AnchorStart as S, Fixed as F};

use crate::screens::gameplay::window;

const SCREEN: u32 = 0x1000_0495;

/// The rows by layout.
#[rustfmt::skip]
pub(super) const ROWS: &[(u32, &[Row])] = &[
    // The game screen: the four frames round the view, in place of the floating windows.
    (0x2100_0005, &[
        row(&[SCREEN], NoPicture),
        row(&[SCREEN, 0x1000_05F7], Drop),
        row(&[SCREEN, 0x1000_05FA], Drop),
        row(&[SCREEN, 0x1000_05FD], Drop),
        row(&[SCREEN, 0x1000_05FF], Drop),
        row(&[SCREEN, 0x1000_0601], Drop),
        row(&[SCREEN, 0x1000_0603], Drop),
        row(&[SCREEN, 0x1000_0611], Drop),
        row(&[SCREEN, 0x1000_0613], Drop),
        row(&[SCREEN, 0x1000_06B5], Drop),
        row(&[SCREEN, 0x1000_06D2], Drop),
        row(&[SCREEN, 0x1000_06D5], Drop),
        row(&[SCREEN], Add(frame(super::TOP_BAR, (0x2100_0013, 0x1000_00E2), [0, 0, 800, 28], [S, S, S, E]))),
        row(&[SCREEN], Add(frame(window::PANEL_STACK, (0x2100_0017, 0x1000_017B), [491, 28, 309, 482], [E, S, S, S]))),
        row(&[SCREEN], Add(frame(window::MAIN_CHAT, (0x2100_0006, 0x1000_000E), [0, 500, 800, 100], [S, E, S, S]))),
        row(&[SCREEN], Add(frame(window::ENV_PANEL, (0x2100_0035, 0x1000_005B), [0, 400, 800, 100], [F, F, F, F]))),
        row(&[SCREEN], Add(frame(window::RADAR, (0x2100_0074, 0x1000_06D3), [680, 0, 120, 140], [E, S, S, E]))),
        row(&[SCREEN, 0x1000_049A], Forget(0x51)),
        row(&[SCREEN, 0x1000_049A], Forget(0x1000_007E)),
    ]),
    // The chat, with the toolbar in its right end.
    (0x2100_0006, &[
        row(&[0x1000_000E], Show),
        row(&[0x1000_000E], Add(frame(window::TOOLBAR, (0x2100_0016, 0x1000_0191), [491, 9, 309, 90], [E, E, S, S]))),
    ]),
    // The view of the world: no border to drag, no least or greatest size.
    (0x2100_000F, &[
        row(&[0x1000_0037, 0x1000_06CA], Drop),
        row(&[0x1000_0037, 0x1000_06CB], Drop),
        row(&[0x1000_0037, 0x1000_06CC], Drop),
        row(&[0x1000_0037, 0x1000_06CD], Drop),
        row(&[0x1000_0037, 0x1000_06CE], Drop),
        row(&[0x1000_0037, 0x1000_06CF], Drop),
        row(&[0x1000_0037, 0x1000_06D0], Drop),
        row(&[0x1000_0037, 0x1000_06D1], Drop),
        row(&[0x1000_0037], Forget(0x3C)),
        row(&[0x1000_0037], Forget(0x3D)),
        row(&[0x1000_0037], Forget(0x3E)),
        row(&[0x1000_0037], Forget(0x3F)),
    ]),
    // The top bar's vitals answer to the side-by-side vitals' name.
    (0x2100_0013, &[
        row(&[0x1000_00E2, 0x1000_00E3], Rename(window::SIDE_VITALS)),
    ]),
    // The side panel: the examination is one of its pages.
    (0x2100_0017, &[
        row(&[0x1000_017B, 0x1000_0180], Add(page(window::EXAMINATION, (0x2100_001C, 0x1000_012C), [0, 0, 300, 362], [S, S, S, S], 6))),
    ]),
    // The radar over the view: nothing to lock and nothing to drag.
    (0x2100_0074, &[
        row(&[0x1000_06D3, 0x1000_0619], Drop),
        row(&[0x1000_06D3, 0x1000_06A3], Drop),
    ]),
    // The combat bar.
    (0x2100_0007, &[
        row(&[0x1000_004B], Size(800, 64)),
        row(&[0x1000_004B, 0x1000_004C], Place(0, 0, 10, 64)),
        row(&[0x1000_004B, 0x1000_004C], Picture(0x0600_1920)),
        row(&[0x1000_004B, 0x1000_004D], Place(10, 0, 690, 64)),
        row(&[0x1000_004B, 0x1000_004D], Picture(0x0600_1921)),
        row(&[0x1000_004B, 0x1000_004E], Place(700, 0, 100, 64)),
        row(&[0x1000_004B, 0x1000_004E], Picture(0x0600_1922)),
        row(&[0x1000_004B, 0x1000_004F], NoPicture),
        row(&[0x1000_004B, 0x1000_0051], Place(9, 24, 100, 15)),
        row(&[0x1000_004B, 0x1000_0051], Edges(S, S, E, S)),
        row(&[0x1000_004B, 0x1000_0052], Place(615, 24, 100, 15)),
        row(&[0x1000_004B, 0x1000_0052], Edges(E, S, S, S)),
        row(&[0x1000_004B, 0x1000_0053], Place(4, 44, 160, 14)),
        row(&[0x1000_004B, 0x1000_0053], Edges(S, E, E, S)),
        row(&[0x1000_004B, 0x1000_0054], Place(165, 44, 120, 14)),
        row(&[0x1000_004B, 0x1000_0054], Edges(S, E, E, S)),
        row(&[0x1000_004B, 0x1000_0055], Place(241, 44, 220, 14)),
        row(&[0x1000_004B, 0x1000_0055], Edges(S, E, E, S)),
        row(&[0x1000_004B, 0x1000_0055], Forget(0x14)),
        row(&[0x1000_004B, 0x1000_0055], Forget(0x17)),
    ]),
    (0x2100_0008, &[
        row(&[0x1000_0063], Size(800, 100)),
        row(&[0x1000_0063], Edges(S, E, S, S)),
        row(&[0x1000_0063], Picture(0x0600_11BB)),
    ]),
    (0x2100_000C, &[
        row(&[0x1000_0073], Size(800, 100)),
        row(&[0x1000_0073], Edges(S, E, S, S)),
        row(&[0x1000_0073], Picture(0x0600_11BB)),
    ]),
    // Secure trade.
    (0x2100_000D, &[
        row(&[0x1000_007A], Size(800, 109)),
        row(&[0x1000_007A, 0x1000_007B], Place(0, 0, 400, 109)),
        row(&[0x1000_007A, 0x1000_007B], Picture(0x0600_129D)),
        row(&[0x1000_007A, 0x1000_007B, 0x1000_007D], Place(396, 0, 3, 109)),
        row(&[0x1000_007A, 0x1000_0083], Place(400, 0, 400, 109)),
        row(&[0x1000_007A, 0x1000_0083], Picture(0x0600_129E)),
        row(&[0x1000_007A, 0x1000_007B], Add(plain(0x1000_007C, [0, 0, 400, 3], [S, S, S, E], 0x0600_1DBE))),
        row(&[0x1000_007A, 0x1000_0083], Add(plain(0x1000_0084, [0, 0, 400, 3], [S, S, S, E], 0x0600_1DC2))),
    ]),
    (0x2100_000E, &[
        row(&[0x1000_008C], Picture(0x0600_129E)),
        row(&[0x1000_008C, 0x1000_0090], Picture(0x0600_129D)),
        row(&[0x1000_008C, 0x1000_0097], Picture(0x0600_129E)),
    ]),
    // Spellcasting.
    (0x2100_0010, &[
        row(&[0x1000_009F], Edges(S, E, S, S)),
        row(&[0x1000_009F, 0x1000_00A0], Edges(S, E, S, S)),
        row(&[0x1000_009F, 0x1000_00A0], Picture(0x0600_129C)),
        row(&[0x1000_009F, 0x1000_00A0, 0x1000_048B], Edges(S, E, E, S)),
        row(&[0x1000_009F, 0x1000_00A1], Picture(0x0600_5F10)),
        row(&[0x1000_009F, 0x1000_00A2], Edges(S, S, S, S)),
    ]),
    // The vendor.
    (0x2100_0012, &[
        row(&[0x1000_00B7], Size(800, 100)),
        row(&[0x1000_00B7], Edges(S, E, S, S)),
        row(&[0x1000_00B7, 0x1000_00B8], Place(0, 0, 800, 100)),
        row(&[0x1000_00B7, 0x1000_00B8, 0x1000_00B9], Edges(S, E, E, S)),
        row(&[0x1000_00B7, 0x1000_00B8, 0x1000_00BA], Edges(S, E, E, S)),
        row(&[0x1000_00B7, 0x1000_00B8, 0x1000_00BB], Edges(S, E, E, S)),
        row(&[0x1000_00B7, 0x1000_00B8, 0x1000_00BC], Place(0, 20, 800, 80)),
        row(&[0x1000_00B7, 0x1000_00B8, 0x1000_00C4], Place(0, 20, 800, 80)),
        row(&[0x1000_00B7, 0x1000_00B8, 0x1000_00CD], Place(0, 20, 800, 80)),
        row(&[0x1000_00DA], Size(800, 80)),
        row(&[0x1000_00DA], Picture(0x0600_129C)),
        row(&[0x1000_00DB], Size(800, 80)),
        row(&[0x1000_00DB], Picture(0x0600_129D)),
        row(&[0x1000_00DC], Size(800, 80)),
        row(&[0x1000_00DC], Picture(0x0600_129E)),
    ]),
    // The toolbar, just high enough for its first row of nine slots. The second row stays below
    // it, out of sight: a list that is hidden takes no items, and its keys use what it holds.
    (0x2100_0016, &[
        row(&[0x1000_0191], Size(309, 90)),
        row(&[0x1000_0191], Edges(E, E, S, S)),
        row(&[0x1000_0191, 0x1000_0197], Place(56, 0, 35, 27)),
        row(&[0x1000_0191, 0x1000_0198], Place(86, 0, 34, 27)),
        row(&[0x1000_0191, 0x1000_0199], Place(116, 0, 34, 27)),
        row(&[0x1000_0191, 0x1000_019A], Place(176, 0, 34, 27)),
        row(&[0x1000_0191, 0x1000_019B], Place(206, 0, 34, 27)),
        row(&[0x1000_0191, 0x1000_019C], Place(237, 0, 10, 27)),
        row(&[0x1000_0191, 0x1000_019E], Place(78, 27, 146, 31)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_019F], Place(0, 0, 146, 31)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_01A0], Place(0, 0, 146, 31)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_01A1], Place(0, 0, 146, 31)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_01A1, 0x0000_0002], Place(0, 0, 146, 31)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_01A2], Place(0, 0, 146, 31)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_01A4], Place(50, 13, 96, 14)),
        row(&[0x1000_0191, 0x1000_019E, 0x1000_01A4, 0x0000_0004], Place(0, 0, 96, 14)),
        row(&[0x1000_0191, 0x1000_01A5], Place(224, 27, 22, 31)),
        row(&[0x1000_0191, 0x1000_01A6], Place(0, 58, 7, 32)),
        row(&[0x1000_0191, 0x1000_01A6], Picture(0x0600_1149)),
        row(&[0x1000_0191, 0x1000_01A7], Place(7, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01A8], Place(39, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01A9], Place(71, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01AA], Place(103, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01AB], Place(135, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01AC], Place(167, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01AD], Place(199, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01AE], Place(231, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01AF], Place(263, 58, 32, 32)),
        row(&[0x1000_0191, 0x1000_01B0], Place(295, 58, 14, 32)),
        row(&[0x1000_0191, 0x1000_01B0], Picture(0x0600_120F)),
        row(&[0x1000_0191, 0x1000_01B1], Place(246, 0, 63, 58)),
        row(&[0x1000_0191, 0x1000_055A], Place(146, 0, 34, 27)),
    ]),
    (0x2100_001A, &[
        row(&[0x1000_011B, 0x1000_011C], Picture(0x0600_1421)),
        row(&[0x1000_011B, 0x1000_011C, 0x1000_011D], Place(0, 0, 278, 337)),
        row(&[0x1000_011B, 0x1000_011C, 0x1000_011D], Picture(0x0600_1421)),
    ]),
    (0x2100_001C, &[
        row(&[0x1000_012C, 0x1000_0140, 0x1000_0335], Edges(S, S, S, S)),
    ]),
    (0x2100_001D, &[
        row(&[0x1000_0167, 0x1000_0168], Picture(0x0600_1421)),
        row(&[0x1000_0167, 0x1000_0168, 0x1000_0169], Place(0, 0, 300, 337)),
    ]),
    (0x2100_0020, &[
        row(&[0x1000_01C1, 0x1000_01C2], Picture(0x0600_1421)),
        row(&[0x1000_01C1, 0x1000_01C2, 0x1000_01C3], Place(0, 0, 300, 337)),
    ]),
    (0x2100_0023, &[
        row(&[0x1000_01CC, 0x1000_01D2], NoPicture),
    ]),
    (0x2100_0025, &[
        row(&[0x1000_01E5], Picture(0x0600_22BA)),
        row(&[0x1000_01E5, 0x1000_01E6], Place(0, 0, 300, 600)),
        row(&[0x1000_01E5, 0x1000_01E6], Edges(S, S, S, S)),
        row(&[0x1000_01E7], Size(291, 28)),
        row(&[0x1000_01E7], Edges(S, S, S, S)),
        row(&[0x1000_01E7], Set(0x3D, 291)),
        row(&[0x1000_01E7], Set(0x3F, 291)),
    ]),
    // The game menu.
    (0x2100_002A, &[
        row(&[0x1000_0202, 0x1000_0617], Hide),
        row(&[0x1000_0202, 0x1000_0203], Place(26, 48, 240, 32)),
        row(&[0x1000_0202, 0x1000_0203], Base(0x2100_0040, 0x1000_02CD)),
        row(&[0x1000_0202, 0x1000_0204], Place(26, 100, 240, 32)),
        row(&[0x1000_0202, 0x1000_0204], Base(0x2100_0040, 0x1000_02CD)),
        row(&[0x1000_0202, 0x1000_0205], Place(26, 204, 240, 32)),
        row(&[0x1000_0202, 0x1000_0205], Base(0x2100_0040, 0x1000_02CD)),
        row(&[0x1000_0202, 0x1000_0206], Place(26, 256, 240, 32)),
        row(&[0x1000_0202, 0x1000_0206], Base(0x2100_0040, 0x1000_02CD)),
        row(&[0x1000_0202, 0x1000_0207], Place(26, 308, 240, 32)),
        row(&[0x1000_0202, 0x1000_0207], Base(0x2100_0040, 0x1000_02CD)),
        row(&[0x1000_0202, 0x1000_05CC], Place(26, 152, 240, 32)),
        row(&[0x1000_0202, 0x1000_05CC], Base(0x2100_0040, 0x1000_02CD)),
    ]),
    (0x2100_002B, &[
        row(&[0x1000_0208, 0x1000_0211], Picture(0x0600_128A)),
        row(&[0x1000_0208, 0x1000_0212], Picture(0x0600_128A)),
        row(&[0x1000_0208, 0x1000_0213], Picture(0x0600_128A)),
        row(&[0x1000_0208, 0x1000_050C], Picture(0x0600_128A)),
    ]),
    (0x2100_002F, &[
        row(&[0x1000_024F], Picture(0x0600_1421)),
    ]),
    (0x2100_0030, &[
        row(&[0x1000_026A], Picture(0x0600_1421)),
        row(&[0x1000_026A, 0x1000_026B, 0x1000_026C], Place(0, 18, 300, 120)),
        row(&[0x1000_026A, 0x1000_0275, 0x1000_0277], Place(0, 22, 100, 18)),
        row(&[0x1000_026A, 0x1000_0275, 0x1000_0279], Place(0, 38, 279, 487)),
    ]),
    (0x2100_0032, &[
        row(&[0x1000_0294], Picture(0x0600_1399)),
    ]),
    (0x2100_0033, &[
        row(&[0x1000_02A7], Picture(0x0600_1399)),
    ]),
    (0x2100_0045, &[
        row(&[0x1000_022F], Picture(0x0600_22BA)),
        row(&[0x1000_0248], StatePicture(0x0000_0001, 0x0600_12C3)),
    ]),
    (0x2100_005D, &[
        row(&[0x1000_0511], Picture(0x0600_1421)),
    ]),
    (0x2100_005E, &[
        row(&[0x1000_052D], Picture(0x0600_1421)),
    ]),
    (0x2100_0060, &[
        row(&[0x1000_053C], Picture(0x0600_1421)),
    ]),
    (0x2100_0067, &[
        row(&[0x1000_055C], Picture(0x0600_22BA)),
    ]),
    (0x2100_0069, &[
        row(&[0x1000_05CD], Picture(0x0600_22BA)),
    ]),
];
