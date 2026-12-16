//! A live world made ready for a conformance case in any world (`world.live`), for every host whose
//! fixture plays one: what the last case left undone, then the character sent to a clear spot by
//! the server's administrator command, typed as the player would, facing north, waited for through
//! portal space until it stands still there, and turned north should it face otherwise
//! (`docs/plugins/conformance.md`, A live world).
//!
//! The making-ready says what to do ([`Do`]); each host does it through its client's own paths,
//! and reads the client for it each frame ([`Read`]).

use dereth_primitives::Position;

/// A clear spot of the live world: a place in the open, level and free of buildings, objects and
/// scenery for `clear` metres about, that the character is put at before a case in any world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// What it is, for the host's log.
    pub name: &'static str,
    /// Its outdoor cell, and the place in its landblock, in metres.
    pub cell: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// The metres of clear, level, open ground about it.
    pub clear: f64,
}

/// The live world's clear spots, the narrowest first: a case takes the first with the ground it
/// asks for. The shore northwest of Holtburg has thirty metres; a high plain far to the west, a
/// hundred.
pub const SPOTS: &[Spot] = &[
    Spot {
        name: "the shore northwest of Holtburg",
        cell: 0xA8B5_0023,
        x: 108.0,
        y: 60.0,
        z: 28.0,
        clear: 30.0,
    },
    Spot {
        name: "the high plain of landblock 0x67AA",
        cell: 0x67AA_0014,
        x: 58.0,
        y: 86.0,
        z: 240.0,
        clear: 100.0,
    },
];

impl Spot {
    /// The first spot with `ground` metres of clear ground; none where no spot has so much.
    #[must_use]
    pub fn for_ground(ground: f64) -> Option<Self> {
        SPOTS.iter().copied().find(|s| s.clear >= ground)
    }

    /// The administrator's command that puts the character there, facing north (the rotation
    /// `1 0 0 0`, w first).
    #[must_use]
    pub fn command(&self) -> String {
        format!(
            "@teleloc {:08X} {} {} {} 1 0 0 0",
            self.cell, self.x, self.y, self.z
        )
    }

    /// How far `p` is from it across the ground, in metres.
    #[must_use]
    pub fn distance(&self, p: &Position) -> f32 {
        let (x, y) = world_xy(p.cell.0, p.frame.origin.x, p.frame.origin.y);
        let (sx, sy) = world_xy(self.cell, self.x, self.y);
        dereth_primitives::num::math::hypotf(x - sx, y - sy)
    }
}

/// A place in a landblock as metres across the whole world.
#[allow(clippy::cast_precision_loss)] // a landblock's column and row
fn world_xy(cell: u32, x: f32, y: f32) -> (f32, f32) {
    let (bx, by) = (cell >> 24, (cell >> 16) & 0xFF);
    (bx as f32 * 192.0 + x, by as f32 * 192.0 + y)
}

/// What a frame reads of the client and the session for a live world.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Read {
    /// The game is on screen, with the player in it.
    pub in_world: bool,
    /// The client is in portal space: the server has sent the character elsewhere, and the
    /// client has not yet said it is there.
    pub portal_space: bool,
    /// The player's place as the client has it, and its run lock.
    pub body: Option<Position>,
    pub autorun: bool,
    pub stance: Option<u32>,
    pub selected: Option<u32>,
    pub open_vendor: Option<u32>,
    /// The character's two option words.
    pub options: Option<(u32, u32)>,
    /// An attack of the host's is underway.
    pub attacking: bool,
    pub trade_open: bool,
    /// The character is in a fellowship.
    pub fellowship: bool,
}

/// What the making-ready asks the host to do, through its client's own paths.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    /// Let go of what the host holds for the plugins: movement and walk controls, the camera's
    /// controls, and a jump left charging, put down without a leap.
    LetGo,
    /// The run lock off.
    RunLockOff,
    StopAttack,
    /// The peace stance.
    Peace,
    /// Nothing selected.
    Deselect,
    CloseVendor,
    CloseTrade,
    LeaveFellowship,
    /// Hide the panels the plugins showed.
    HidePanels,
    /// One of the character's options back as the first case found it: its number in the
    /// options' list, and on or off.
    SetOption {
        option: u32,
        on: bool,
    },
    /// A line typed in the chat bar, as the player's.
    Say(String),
    /// Turn in place to face north.
    FaceNorth,
}

/// How far from its spot, in metres, the character counts as there.
pub const AT_SPOT: f32 = 1.0;
/// How long, in seconds, the character stands still at its spot before a case begins.
pub const STILL_FOR: f64 = 1.0;
/// The longest, in seconds, the character takes to reach its spot.
pub const REACH_WITHIN: f64 = 60.0;
/// How near north, in degrees, the character counts as facing it, and the longest it takes to
/// turn there, in seconds.
pub const FACED_WITHIN: f32 = 3.0;
pub const TURN_WITHIN: f64 = 10.0;
/// The peace stance.
pub const PEACE: u32 = 1;

/// What a host keeps across a live world's cases: the character's options as the first case found
/// them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Found {
    options: Option<(u32, u32)>,
}

/// Where a live world's making-ready is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Undo what the last case left.
    Undo,
    /// Send the character to its spot.
    Send,
    /// Wait for it there, through portal space and out, standing still.
    Arrive {
        since: f64,
        sent: bool,
        still: Option<(Position, f64)>,
    },
    /// Wait for it to face north.
    Turn { since: f64 },
}

/// What a frame's step of a live world's making-ready came to.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveStep {
    Working,
    Ready,
    Failed(String),
}

/// A live world made ready for a case in any world, over frames (see the module documentation).
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub spot: Spot,
    stage: Stage,
    /// How far the character went between the last two frames it was at its spot, for the
    /// failure's words.
    last_moved: Option<f32>,
    /// The frames waited for it there, and how many of them were in portal space.
    waited: (u32, u32),
}

impl Live {
    /// The making-ready for a case that needs `ground` metres of clear ground; none where no spot
    /// has so much.
    #[must_use]
    pub fn for_ground(ground: f64) -> Option<Self> {
        Some(Self {
            spot: Spot::for_ground(ground)?,
            stage: Stage::Undo,
            last_moved: None,
            waited: (0, 0),
        })
    }

    /// One frame's step at `now`: what the host is to do goes to `out`.
    pub fn step(
        &mut self,
        now: f64,
        read: &Read,
        found: &mut Found,
        out: &mut Vec<Do>,
    ) -> LiveStep {
        if !read.in_world {
            return LiveStep::Failed("the character is not in the world".to_owned());
        }
        match self.stage {
            Stage::Undo => {
                undo(read, found, out);
                self.stage = Stage::Send;
                LiveStep::Working
            }
            Stage::Send => {
                out.push(Do::Say(self.spot.command()));
                self.stage = Stage::Arrive {
                    since: now,
                    sent: false,
                    still: None,
                };
                LiveStep::Working
            }
            Stage::Arrive { since, sent, still } => {
                self.waited.0 += 1;
                self.waited.1 += u32::from(read.portal_space);
                if now - since > REACH_WITHIN {
                    return LiveStep::Failed(if sent {
                        let away = read.body.map_or_else(
                            || "with no place".to_owned(),
                            |b| format!("{:.1} m from it", self.spot.distance(&b)),
                        );
                        format!(
                            "the character did not stand still at {} within {REACH_WITHIN} \
                             seconds: it was {away}{}",
                            self.spot.name,
                            if read.autorun { ", running" } else { "" }
                        ) + if read.portal_space {
                            ", in portal space"
                        } else {
                            ""
                        } + &self
                            .last_moved
                            .map_or_else(String::new, |m| format!(", moving {m:.2} m a frame"))
                            + &format!(
                                " ({} of {} frames in portal space)",
                                self.waited.1, self.waited.0
                            )
                    } else {
                        format!(
                            "the server did not send the character to {}",
                            self.spot.name
                        )
                    });
                }
                // Sent once the client has gone into portal space; there once it is out of it.
                if read.portal_space {
                    self.stage = Stage::Arrive {
                        since,
                        sent: true,
                        still: None,
                    };
                    return LiveStep::Working;
                }
                let there = read
                    .body
                    .filter(|b| sent && !read.autorun && self.spot.distance(b) <= AT_SPOT);
                if let (Some(b), Some((p, _))) = (there, still) {
                    self.last_moved = Some(if p.cell == b.cell {
                        moved(&p, &b)
                    } else {
                        f32::INFINITY
                    });
                }
                let still = match (there, still) {
                    (Some(b), Some((p, t))) if p.cell == b.cell && moved(&p, &b) < 0.05 => {
                        if now - t >= STILL_FOR {
                            if facing(&b) <= FACED_WITHIN {
                                return LiveStep::Ready;
                            }
                            out.push(Do::FaceNorth);
                            self.stage = Stage::Turn { since: now };
                            return LiveStep::Working;
                        }
                        Some((p, t))
                    }
                    (Some(b), _) => Some((b, now)),
                    (None, _) => None,
                };
                self.stage = Stage::Arrive { since, sent, still };
                LiveStep::Working
            }
            Stage::Turn { since } => match read.body {
                Some(b) if facing(&b) <= FACED_WITHIN => LiveStep::Ready,
                _ if now - since > TURN_WITHIN => LiveStep::Failed(format!(
                    "the character did not face north within {TURN_WITHIN} seconds"
                )),
                _ => LiveStep::Working,
            },
        }
    }
}

/// How far from north the body faces, in degrees.
#[allow(clippy::cast_possible_truncation)] // degrees
fn facing(b: &Position) -> f32 {
    let h = crate::places::heading(b) as f32;
    h.min(360.0 - h)
}

/// How far the body went from `a` to `b` in one cell, in metres.
fn moved(a: &Position, b: &Position) -> f32 {
    let (a, b) = (a.frame.origin, b.frame.origin);
    dereth_primitives::Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z).magnitude()
}

/// What the last case left, to be undone.
fn undo(read: &Read, found: &mut Found, out: &mut Vec<Do>) {
    out.push(Do::LetGo);
    if read.autorun {
        out.push(Do::RunLockOff);
    }
    if read.attacking {
        out.push(Do::StopAttack);
    }
    if read.stance.is_some_and(|s| s != PEACE) {
        out.push(Do::Peace);
    }
    if read.selected.is_some_and(|s| s != 0) {
        out.push(Do::Deselect);
    }
    if read.open_vendor.is_some_and(|v| v != 0) {
        out.push(Do::CloseVendor);
    }
    if read.trade_open {
        out.push(Do::CloseTrade);
    }
    if read.fellowship {
        out.push(Do::LeaveFellowship);
    }
    out.push(Do::HidePanels);
    // The options as the first case found them.
    match (found.options, read.options) {
        (None, now) => found.options = now,
        (Some(was), Some(now)) if was != now => {
            use dereth_client_model::player::options::{Options, PLAYER_OPTIONS};
            let (was, is) = (
                Options {
                    options: was.0,
                    options2: was.1,
                },
                Options {
                    options: now.0,
                    options2: now.1,
                },
            );
            for option in 0..PLAYER_OPTIONS.len() {
                if was.get(option) != is.get(option) {
                    out.push(Do::SetOption {
                        option: u32::try_from(option).unwrap_or(u32::MAX),
                        on: was.get(option),
                    });
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_primitives::{CellId, Frame, Quat, Vec3};

    /// The shore's spot, facing `heading` degrees, `north` metres north of it.
    fn at_shore(north: f32, heading: f32) -> Position {
        Position::new(
            CellId(0xA8B5_0023),
            Frame::new(
                Vec3::new(108.0, 60.0 + north, 28.0),
                Quat::from_heading(heading),
            ),
        )
    }

    fn in_world(body: Position) -> Read {
        Read {
            in_world: true,
            body: Some(body),
            stance: Some(PEACE),
            options: Some((1, 2)),
            ..Read::default()
        }
    }

    /// Steps the making-ready at `t` with `read`, answering its step and what it asked.
    fn step(live: &mut Live, found: &mut Found, t: f64, read: &Read) -> (LiveStep, Vec<Do>) {
        let mut out = Vec::new();
        (live.step(t, read, found, &mut out), out)
    }

    /// Behaviour: plugins.conformance.a-live-world-is-made-ready-through-portal-space-standing-still-facing-north
    #[test]
    fn a_live_world_is_made_ready_through_portal_space_standing_still_facing_north() {
        let mut found = Found::default();
        let mut live = Live::for_ground(30.0).expect("a spot with thirty metres");
        assert_eq!(live.spot.name, "the shore northwest of Holtburg");
        let away = Read {
            autorun: true,
            selected: Some(0x5000_0001),
            ..in_world(at_shore(40.0, 90.0))
        };
        let (s, did) = step(&mut live, &mut found, 0.0, &away);
        assert_eq!(s, LiveStep::Working);
        assert_eq!(
            did,
            [Do::LetGo, Do::RunLockOff, Do::Deselect, Do::HidePanels]
        );
        let (_, did) = step(&mut live, &mut found, 0.1, &away);
        assert_eq!(
            did,
            [Do::Say("@teleloc A8B50023 108 60 28 1 0 0 0".to_owned())]
        );
        // Not there until the client has been through portal space and out.
        let there = in_world(at_shore(0.0, 0.0));
        assert_eq!(
            step(&mut live, &mut found, 0.2, &there).0,
            LiveStep::Working
        );
        let tunnel = Read {
            portal_space: true,
            ..there
        };
        assert_eq!(
            step(&mut live, &mut found, 0.5, &tunnel).0,
            LiveStep::Working
        );
        assert_eq!(
            step(&mut live, &mut found, 3.0, &there).0,
            LiveStep::Working
        );
        // Standing still a second there, facing north: ready.
        assert_eq!(
            step(&mut live, &mut found, 3.5, &there).0,
            LiveStep::Working
        );
        assert_eq!(step(&mut live, &mut found, 4.0, &there).0, LiveStep::Ready);
        assert!(Live::for_ground(101.0).is_none(), "no spot has so much");
    }

    /// Behaviour: plugins.conformance.a-live-world-puts-back-the-options-the-first-case-found
    #[test]
    fn the_options_a_case_changed_are_put_back_as_the_first_case_found_them() {
        let mut found = Found::default();
        let here = in_world(at_shore(0.0, 0.0));
        let mut first = Live::for_ground(30.0).expect("a spot");
        let (_, did) = step(&mut first, &mut found, 0.0, &here);
        assert!(!did.iter().any(|d| matches!(d, Do::SetOption { .. })));
        let changed = Read {
            options: Some((1 | 0x0000_0400, 2)),
            ..here
        };
        let mut next = Live::for_ground(30.0).expect("a spot");
        let (_, did) = step(&mut next, &mut found, 10.0, &changed);
        let set: Vec<&Do> = did
            .iter()
            .filter(|d| matches!(d, Do::SetOption { .. }))
            .collect();
        assert_eq!(set.len(), 1, "{did:?}");
        assert!(matches!(set[0], Do::SetOption { on: false, .. }), "{did:?}");
    }
}
