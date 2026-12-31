//! Where the player's windows stand, and the same places on a screen of another size.
//!
//! An interface drawn twice as large has a screen half as wide and as high to lay itself out on.
//! The places a player gave their windows on the one are not places on the other: a window at the
//! right edge would be past it. [`WindowPlaces::on`] carries them over, each window wholly on the
//! screen: as far from the edge it was nearest to as before, or, where that is past the middle,
//! the same share of the way across.

use std::collections::BTreeMap;

use dereth_ui::persist::{SavedWindow, ScreenLayout};
use dereth_ui::region::Box2D;
use dereth_ui::ElementId;

use super::floaty::{FLOATY_CHAT_WINDOWS, GAMEPLAY_WINDOWS};
use crate::screens::gameplay::window;

/// The main chat while its maximize button has grown it, or after: whether it is maximized, and
/// the place and height it goes back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatGrowth {
    pub maximized: bool,
    pub old_y: i32,
    pub old_height: i32,
}

/// The places of the game's movable windows on one size of screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowPlaces {
    /// The screen they are places on.
    pub screen: (i32, i32),
    pub windows: BTreeMap<ElementId, Box2D>,
    pub chat: ChatGrowth,
    /// The page the combat and the environment window each had up, whose size the window has.
    pub pages: BTreeMap<ElementId, ElementId>,
    /// A layout file placed them, so the character's own record of its windows does not.
    pub from_file: bool,
}

/// One extent on a side `from` long, on a side `to` long: as far from its nearer end as it was, or
/// the same share of the way along when that is past the middle, in the middle when it was there,
/// and never past an end. Between two sides of one length nothing moves.
fn carry(at: i32, size: i32, most: i32, from: i32, to: i32) -> (i32, i32) {
    if from == to {
        return (at, size);
    }
    let (near, far) = (at, from - at - size);
    let size = size.min(most).min(to);
    let room = to - size;
    let from_end = |v: i32| {
        if v <= room / 2 {
            return v;
        }
        let share = i64::from(v) * i64::from(room) / i64::from((near + far).max(1));
        i32::try_from(share).unwrap_or(room)
    };
    let at = if (near - far).abs() <= 1 {
        room / 2
    } else if near < far {
        from_end(near)
    } else {
        room - from_end(far)
    };
    (at.clamp(0, room), size)
}

/// The largest a chat window is carried over at: half of the new side, or the share of the old
/// one it had when that was more. A chat sized for a large screen would cover a small one.
fn chat_most(size: i32, from: i32, to: i32) -> i32 {
    let share = i64::from(size) * i64::from(to) / i64::from(from.max(1));
    i32::try_from(share).unwrap_or(to).max(to / 2)
}

impl WindowPlaces {
    /// The windows of a layout file, on the `screen` it is for.
    #[must_use]
    pub fn of_file(file: &ScreenLayout, screen: (i32, i32)) -> Self {
        let windows = file.windows.iter().filter_map(|(tag, w)| {
            let slot = GAMEPLAY_WINDOWS
                .iter()
                .find(|s| std::str::from_utf8(s.tag).is_ok_and(|t| t == *tag))?;
            Some((slot.element, Box2D::from_xywh(w.x, w.y, w.w, w.h)))
        });
        Self {
            screen,
            windows: windows.collect(),
            from_file: true,
            ..Self::default()
        }
    }

    /// The places as a layout file.
    #[must_use]
    pub fn to_file(&self) -> ScreenLayout {
        let windows = GAMEPLAY_WINDOWS.iter().filter_map(|slot| {
            let b = self.windows.get(&slot.element)?;
            let tag = std::str::from_utf8(slot.tag).ok()?;
            let known = dereth_ui::persist::WINDOWS.iter().find(|w| w.tag == tag)?;
            Some((
                known.tag,
                SavedWindow {
                    x: b.x0,
                    y: b.y0,
                    w: b.width(),
                    h: b.height(),
                },
            ))
        });
        ScreenLayout {
            windows: windows.collect(),
        }
    }

    /// The same windows on a screen of another size, every one of them wholly on it. On a screen
    /// of the same size they are what they were.
    #[must_use]
    pub fn on(&self, screen: (i32, i32)) -> Self {
        let (from, to) = (self.screen, screen);
        let windows = self
            .windows
            .iter()
            .map(|(id, b)| (*id, Self::carried(*id, *b, from, to)))
            .collect();
        // The height a maximized chat goes back to, at the place it goes back to.
        let (old_y, old_height) = carry(
            self.chat.old_y,
            self.chat.old_height,
            chat_most(self.chat.old_height, from.1, to.1),
            from.1,
            to.1,
        );
        Self {
            screen,
            windows,
            chat: ChatGrowth {
                old_y,
                old_height,
                ..self.chat
            },
            ..self.clone()
        }
    }

    fn carried(id: ElementId, b: Box2D, from: (i32, i32), to: (i32, i32)) -> Box2D {
        if from == to {
            return b;
        }
        if id == window::SMART_BOX {
            // The view of the world is a share of the screen: all of it, unless the player made
            // it smaller.
            let share = |v: i32, from: i32, to: i32| {
                i32::try_from(i64::from(v) * i64::from(to) / i64::from(from.max(1))).unwrap_or(to)
            };
            return Box2D::new(
                share(b.x0, from.0, to.0),
                share(b.y0, from.1, to.1),
                share(b.x1 + 1, from.0, to.0) - 1,
                share(b.y1 + 1, from.1, to.1) - 1,
            );
        }
        let chat = id == window::MAIN_CHAT || FLOATY_CHAT_WINDOWS.contains(&id);
        let most = |size: i32, from: i32, to: i32| {
            if chat {
                chat_most(size, from, to)
            } else {
                to
            }
        };
        let (w, h) = (b.width(), b.height());
        let (x, w) = carry(b.x0, w, most(w, from.0, to.0), from.0, to.0);
        let (y, h) = carry(b.y0, h, most(h, from.1, to.1), from.1, to.1);
        Box2D::from_xywh(x, y, w, h)
    }

    /// These places with what the player changed on another screen, where the windows were carried
    /// to `was` and are at `is` now: a window moved there is carried back, and one that was not is
    /// where it is here.
    #[must_use]
    pub fn with_changes(&self, was: &Self, is: &Self) -> Self {
        let back = is.on(self.screen);
        let mut out = self.clone();
        for (id, b) in &back.windows {
            let chat = *id == window::MAIN_CHAT && was.chat != is.chat;
            if chat
                || was.windows.get(id) != is.windows.get(id)
                || was.pages.get(id) != is.pages.get(id)
            {
                out.windows.insert(*id, *b);
            }
            if chat {
                out.chat = back.chat;
            }
        }
        out.pages = back.pages;
        out
    }

    /// Take every window `other` places at its place there.
    pub fn take(&mut self, other: &Self) {
        self.windows
            .extend(other.windows.iter().map(|(id, b)| (*id, *b)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: (i32, i32) = (3840, 2160);
    const HALF: (i32, i32) = (1920, 1080);

    fn places(windows: &[(ElementId, Box2D)]) -> WindowPlaces {
        WindowPlaces {
            screen: FULL,
            windows: windows.iter().copied().collect(),
            ..WindowPlaces::default()
        }
    }

    /// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
    ///
    /// Windows left at the edges, in the middle and across the whole screen are on a screen half
    /// the size where they were on the first: as far from the nearer edge, in the middle, and
    /// over the whole of it.
    #[test]
    fn windows_keep_their_distance_from_the_nearer_edge_on_a_smaller_screen() {
        let there = places(&[
            (window::SMART_BOX, Box2D::from_xywh(0, 0, 3840, 2160)),
            (window::TOOLBAR, Box2D::from_xywh(3500, 2020, 300, 120)),
            (window::RADAR, Box2D::from_xywh(3700, 10, 130, 150)),
            (window::MAIN_CHAT, Box2D::from_xywh(8, 1950, 500, 200)),
            (window::EXAMINATION, Box2D::from_xywh(1770, 900, 300, 360)),
        ])
        .on(HALF);
        assert_eq!(there.screen, HALF);
        let at = |id| there.windows[&id];
        assert_eq!(at(window::SMART_BOX), Box2D::from_xywh(0, 0, 1920, 1080));
        assert_eq!(at(window::TOOLBAR), Box2D::from_xywh(1580, 940, 300, 120));
        assert_eq!(at(window::RADAR), Box2D::from_xywh(1780, 10, 130, 150));
        assert_eq!(at(window::MAIN_CHAT), Box2D::from_xywh(8, 870, 500, 200));
        assert_eq!(
            at(window::EXAMINATION),
            Box2D::from_xywh(810, 360, 300, 360)
        );
    }

    /// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
    ///
    /// A window farther from both edges than half the smaller screen is the same share of the way
    /// across it, and not in its middle over the player.
    #[test]
    fn a_window_far_from_every_edge_is_the_same_share_of_the_way_across() {
        let was = places(&[(window::RADAR, Box2D::from_xywh(2900, 720, 120, 140))]);
        let there = was.on((1280, 720)).windows[&window::RADAR];
        // 820 of 3720 from the right, 720 of 2020 from the top.
        assert_eq!(there, Box2D::from_xywh(905, 206, 120, 140));
    }

    /// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
    ///
    /// Wherever a window was, and however large, it is wholly on the smaller screen, also when it
    /// was partly past the edge of the first; and on a screen of the same size nothing moves,
    /// that window included.
    #[test]
    fn every_window_is_wholly_on_the_other_screen() {
        for screen in [HALF, (1280, 720), (1280, 648), (2560, 1440)] {
            for x in (-200..3900).step_by(97) {
                for y in (-100..2200).step_by(89) {
                    for (w, h) in [(130, 150), (1200, 900), (3840, 2160)] {
                        for id in [window::TOOLBAR, window::MAIN_CHAT] {
                            let was = places(&[(id, Box2D::from_xywh(x, y, w, h))]);
                            assert_eq!(was.on(FULL), was);
                            let b = was.on(screen).windows[&id];
                            assert!(
                                b.x0 >= 0
                                    && b.y0 >= 0
                                    && b.x1 < screen.0
                                    && b.y1 < screen.1
                                    && b.width() > 0
                                    && b.height() > 0,
                                "{w}x{h} at ({x}, {y}) is {b:?} on {screen:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
    ///
    /// Of windows carried to a small screen, the one the player moves there is carried back and
    /// the others are at their first places to the pixel, one too large for the small screen and
    /// one far from the large one's edges among them.
    #[test]
    fn only_what_was_moved_on_a_small_screen_changes_on_the_large_one() {
        let first = places(&[
            (window::RADAR, Box2D::from_xywh(2900, 680, 120, 140)),
            (window::MAIN_CHAT, Box2D::from_xywh(200, 700, 1700, 900)),
            (window::TOOLBAR, Box2D::from_xywh(3500, 2020, 300, 120)),
        ]);
        let was = first.on((1600, 900));
        assert_eq!(first.with_changes(&was, &was), first);
        let mut is = was.clone();
        let moved = Box2D::from_xywh(1290, 20, 300, 120);
        is.windows.insert(window::TOOLBAR, moved);
        let mut want = first.clone();
        let back = Box2D::from_xywh(3530, 20, 300, 120);
        want.windows.insert(window::TOOLBAR, back);
        assert_eq!(first.with_changes(&was, &is), want);
    }

    /// Behaviour: window.interface-scale.saved-windows-stay-on-the-screen
    ///
    /// A chat sized for the large screen takes no more than half of the small one, or the share
    /// it had when that was more; a window of another kind keeps the size its contents need.
    #[test]
    fn a_large_chat_is_carried_over_at_half_the_smaller_screen_at_most() {
        let of = |id, w, h| {
            let b = places(&[(id, Box2D::from_xywh(0, 0, w, h))])
                .on(HALF)
                .windows[&id];
            (b.width(), b.height())
        };
        assert_eq!(of(window::MAIN_CHAT, 1400, 1000), (960, 540));
        assert_eq!(of(window::MAIN_CHAT, 3000, 400), (1500, 400));
        assert_eq!(of(window::PANEL_STACK, 310, 700), (310, 700));
    }
}
