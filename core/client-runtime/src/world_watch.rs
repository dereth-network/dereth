//! What kept the world from being drawn whole while the player is in it.
//!
//! Every frame drawn while the player stands in the world (not in the portal tunnel, not fading
//! out to log off, not on a screen before the world) is looked at for the things that leave the
//! world, or a part of it, undrawn: a draw that failed and was skipped, the viewer's room drawn
//! from outdoors because the scene holds no drawing of it, the player's body out of every cell,
//! the client blocking for the cells round the player, the world hidden, no landblock built.
//! When one of them has lasted [`REPORT_AFTER`](crate::world_watch::REPORT_AFTER) seconds one warning says which, with the cells,
//! the blocking state and the landblock count, once for that stretch; a frame with none of them
//! ends the stretch.

use dereth_primitives::CellId;

/// How long, in seconds of the frame clock, a stretch lasts before it is reported.
pub const REPORT_AFTER: f64 = 1.0;

/// One thing that kept the world from being drawn whole on a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// The world was hidden with no tunnel in its place.
    Hidden,
    /// This many draws failed and were skipped.
    DrawsFailed(u64),
    /// The world's drawing failed outright.
    DrawFailed,
    /// The viewer's room is one the scene holds no drawing of: the world was drawn from outdoors.
    RoomNotDrawn(crate::present::RoomNotDrawn),
    /// The player's body is out of every cell.
    BodyOutOfCells,
    /// The client is blocking for the cells round the player.
    BlockingForCells,
    /// No landblock is built.
    NoBlocks,
}

impl std::fmt::Display for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hidden => write!(f, "the world is hidden with no portal tunnel"),
            Self::DrawsFailed(n) => write!(f, "{n} draw(s) failed and were skipped"),
            Self::DrawFailed => write!(f, "drawing the world failed"),
            Self::RoomNotDrawn(r) => {
                let (rx, ry) = r.room_block();
                write!(
                    f,
                    "the viewer's room {:#010X} of block {:#04X}{:02X} is not held for drawing, so \
                     the world is drawn as from outdoors; ",
                    r.room.0, rx, ry
                )?;
                match (r.viewer_block, r.blocks_apart()) {
                    (Some((vx, vy)), Some(apart)) => write!(
                        f,
                        "the window is on block {vx:#04X}{vy:02X}, {apart} block(s) away"
                    ),
                    _ => write!(f, "the window has no block"),
                }
            }
            Self::BodyOutOfCells => write!(f, "the player's body is out of every cell"),
            Self::BlockingForCells => {
                write!(f, "the client is blocking for the cells round the player")
            }
            Self::NoBlocks => write!(f, "no landblock is built"),
        }
    }
}

/// One frame as the watch sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    /// What kept the world from being drawn whole; empty when nothing did.
    pub gates: Vec<Gate>,
    /// The viewer's cell.
    pub viewer_cell: Option<CellId>,
    /// The player's cell, and whether the body stands in it.
    pub body_cell: Option<(CellId, bool)>,
    /// Whether the client is blocking for the cells round the player.
    pub blocking: bool,
    /// How many landblocks are built.
    pub blocks: usize,
}

/// The watch: when the current stretch began, and whether it has been reported.
#[derive(Debug, Default)]
pub struct WorldWatch {
    since: Option<f64>,
    reported: bool,
    /// The failed-draw count last seen, so each frame counts only its own.
    failed_seen: u64,
    /// Every report made, in order.
    pub reports: Vec<String>,
}

impl WorldWatch {
    /// The draws failed since the last frame, out of the device's running count `total`.
    pub fn failed_since(&mut self, total: u64) -> u64 {
        let new = total.saturating_sub(self.failed_seen);
        self.failed_seen = total;
        new
    }

    /// Look at one frame at `now`: `None` when the player is not in the world to be drawn (the
    /// tunnel, a log-off, the screens before the world). Returns the report, when this frame is
    /// the one that makes it.
    pub fn observe(&mut self, now: f64, look: Option<&Look>) -> Option<&str> {
        let Some(look) = look.filter(|l| !l.gates.is_empty()) else {
            self.since = None;
            self.reported = false;
            return None;
        };
        let since = *self.since.get_or_insert(now);
        if self.reported || now - since < REPORT_AFTER {
            return None;
        }
        self.reported = true;
        let gates: Vec<String> = look.gates.iter().map(ToString::to_string).collect();
        let cell =
            |c: Option<CellId>| c.map_or_else(|| "none".to_owned(), |c| format!("{:#010X}", c.0));
        let body = look.body_cell.map_or_else(
            || "no body".to_owned(),
            |(c, inside)| {
                format!(
                    "{:#010X}{}",
                    c.0,
                    if inside { "" } else { " (out of every cell)" }
                )
            },
        );
        let report = format!(
            "the world has not been drawn whole for {:.1} s: {}; viewer cell {}, body cell {}, \
             blocking for cells: {}, {} landblock(s) built",
            now - since,
            gates.join("; "),
            cell(look.viewer_cell),
            body,
            if look.blocking { "yes" } else { "no" },
            look.blocks
        );
        tracing::warn!("{report}");
        self.reports.push(report);
        self.reports.last().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (a diagnostic: what the log says when the world is not drawn whole).
    use super::*;

    fn out_of_cells() -> Look {
        Look {
            gates: vec![Gate::BodyOutOfCells],
            viewer_cell: None,
            body_cell: Some((CellId(0xA9B4_0021), false)),
            blocking: false,
            blocks: 289,
        }
    }

    /// A stretch is reported once, when it has lasted a second, and a frame without a gate ends
    /// it so that the next stretch is reported again.
    #[test]
    fn a_stretch_is_reported_once_after_a_second_and_a_clean_frame_ends_it() {
        let mut w = WorldWatch::default();
        let look = out_of_cells();
        assert!(w.observe(10.0, Some(&look)).is_none(), "the stretch begins");
        assert!(w.observe(10.9, Some(&look)).is_none(), "under a second");
        let report = w
            .observe(11.0, Some(&look))
            .expect("a second on")
            .to_owned();
        assert!(report.contains("out of every cell"), "{report}");
        assert!(report.contains("0xA9B40021"), "{report}");
        assert!(report.contains("289 landblock(s)"), "{report}");
        assert!(
            w.observe(30.0, Some(&look)).is_none(),
            "once for the stretch"
        );
        assert!(
            w.observe(31.0, Some(&Look::default())).is_none(),
            "a clean frame"
        );
        assert!(
            w.observe(32.0, Some(&look)).is_none(),
            "a new stretch begins"
        );
        assert!(w.observe(33.0, Some(&look)).is_some(), "and is reported");
        assert!(
            w.observe(40.0, None).is_none(),
            "not in the world: the stretch ends"
        );
        assert!(w.observe(40.5, Some(&look)).is_none());
        assert_eq!(w.reports.len(), 2);
    }

    /// An undrawn room is reported with its own block and the block the window stood on, and
    /// how far apart they are: a room authored outside its block shows as a room whose block is
    /// not the window's.
    #[test]
    fn an_undrawn_room_names_its_block_and_the_windows() {
        let mut w = WorldWatch::default();
        let look = Look {
            gates: vec![Gate::RoomNotDrawn(crate::present::RoomNotDrawn {
                room: CellId(0x8602_0110),
                viewer_block: Some((0x86, 0x00)),
            })],
            viewer_cell: Some(CellId(0x8602_0110)),
            body_cell: Some((CellId(0x8602_0110), true)),
            blocking: false,
            blocks: 289,
        };
        assert!(w.observe(1.0, Some(&look)).is_none());
        let report = w.observe(2.0, Some(&look)).expect("a second on");
        assert!(report.contains("0x86020110 of block 0x8602"), "{report}");
        assert!(
            report.contains("the window is on block 0x8600, 2 block(s) away"),
            "{report}"
        );
        let none = Gate::RoomNotDrawn(crate::present::RoomNotDrawn {
            room: CellId(0x8602_0110),
            viewer_block: None,
        });
        assert!(none.to_string().contains("the window has no block"));
    }

    /// Only the draws a frame failed are counted for it.
    #[test]
    fn each_frame_counts_only_its_own_failed_draws() {
        let mut w = WorldWatch::default();
        assert_eq!(w.failed_since(0), 0);
        assert_eq!(w.failed_since(3), 3);
        assert_eq!(w.failed_since(3), 0);
        assert_eq!(w.failed_since(5), 2);
    }
}
