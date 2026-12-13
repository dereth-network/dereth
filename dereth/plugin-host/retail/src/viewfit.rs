//! The view fit (the client fix `view-fit`): the 3D view put back after the display shrank it.
//!
//! The client keeps the size of its 3D view with the character, saved whenever the view changes
//! size, and gives it back at every login. When the display shrinks (another client taking the
//! screen at a smaller size, or a reset to a smaller mode), the view shrinks with it and is saved
//! so; when the display grows again, the view stays small, at every login after.
//!
//! - **Only after a shrink the host saw.** The host looks at the display's size and the view's box
//!   twice a second in the world ([`ViewFit::seen`]). When the display shrinks and the view changes
//!   with it (within [`WITH_THE_DISPLAY`] seconds), the view as it was is kept, with the display's
//!   size then, for the character, in the host's settings folder ([`FILE`]).
//! - **Put back** when the display is again at least that size and the view still isn't back: the
//!   view's own resizing and moving, as the client's layouts do, which the client saves with the
//!   character as ever. Within a session the client lays the view out again itself when the
//!   display grows, so the host waits out [`WITH_THE_DISPLAY`] after a display change first; at a
//!   login, where the client gives back the small size it saved, the host puts it back at once. A
//!   few tries ([`TRIES`]), then the host gives up until the next login.
//! - **A view the player sized is the player's.** A change of the view with no display change
//!   around it lets a kept size go, and a view nobody shrank is never touched.

use std::collections::BTreeMap;

/// The player's file of kept views, in the host's settings folder.
pub const FILE: &str = "view-fit.toml";

/// How long after a display change a change of the view counts as the display's doing, in
/// seconds.
pub const WITH_THE_DISPLAY: f64 = 2.0;

/// How many times the view is put back before the host gives up until the next login.
pub const TRIES: u32 = 3;

/// A box on the screen: its top-left corner and its size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewBox {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl std::fmt::Display for ViewBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{} at {},{}", self.width, self.height, self.x, self.y)
    }
}

/// What the host sees: the display's size and the 3D view's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub display: (i32, i32),
    pub view: ViewBox,
}

/// A view kept to put back: the view as it was, and the display's size then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    pub display: (i32, i32),
    pub view: ViewBox,
}

/// What the view fit asks of the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Nothing.
    Nothing,
    /// Put the view back to this box.
    PutBack(ViewBox),
}

/// The view fit for one character's time in the world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewFit {
    /// The view kept to put back, if any.
    kept: Option<Kept>,
    /// What was seen last.
    last: Option<Seen>,
    /// When the display last changed size.
    display_changed_at: Option<f64>,
    /// What was seen last before the display changed: the view may be laid out for the new
    /// display a look or more after the display changed, and is judged against this.
    before: Option<Seen>,
    /// The box last put back, and how many times.
    putting: Option<(ViewBox, u32)>,
    /// The host has given up until the next login.
    gave_up: bool,
}

/// One look's outcome: what to ask of the client, the lines for the host's log, and whether the
/// kept view changed (to be written to the player's file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub act: Act,
    pub said: Vec<String>,
    pub kept_changed: bool,
}

/// Whether `a` is smaller than `b` on either side.
fn smaller(a: (i32, i32), b: (i32, i32)) -> bool {
    a.0 < b.0 || a.1 < b.1
}

impl ViewFit {
    /// The view fit at a login, with the view kept for the character, if any.
    #[must_use]
    pub fn new(kept: Option<Kept>) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    /// The view kept to put back.
    #[must_use]
    pub fn kept(&self) -> Option<Kept> {
        self.kept
    }

    /// The host sees `seen` at `now` (seconds on its steady clock).
    pub fn seen(&mut self, seen: Seen, now: f64) -> Outcome {
        let mut out = Outcome {
            act: Act::Nothing,
            said: Vec::new(),
            kept_changed: false,
        };
        let last = self.last.replace(seen);
        if let Some(last) = last {
            let within = |at: Option<f64>| at.is_some_and(|at| now - at <= WITH_THE_DISPLAY);
            if seen.display != last.display {
                // What was seen before the display changed, kept until the view follows it.
                if !within(self.display_changed_at) || self.before.is_none() {
                    self.before = Some(last);
                }
                self.display_changed_at = Some(now);
            }
            let by_the_display = within(self.display_changed_at);
            if seen.view != last.view {
                let base = self.before.filter(|_| by_the_display).unwrap_or(last);
                if by_the_display {
                    // The view has followed the display: the next change starts afresh.
                    self.before = None;
                }
                if smaller(seen.display, base.display) && by_the_display {
                    if self.kept.is_none() {
                        self.kept = Some(Kept {
                            display: base.display,
                            view: base.view,
                        });
                        out.kept_changed = true;
                        out.said.push(format!(
                            "view fit: the display went from {}x{} to {}x{} and the 3D view with it; {} is kept to put back",
                            base.display.0, base.display.1, seen.display.0, seen.display.1, base.view
                        ));
                    }
                } else if !by_the_display
                    && self.putting.is_none_or(|(b, _)| b != seen.view)
                    && self.kept.take().is_some()
                {
                    out.kept_changed = true;
                    out.said.push(format!(
                        "view fit: the player sized the 3D view to {}, so the kept size is let go",
                        seen.view
                    ));
                }
            }
        }
        let Some(kept) = self.kept else {
            self.putting = None;
            return out;
        };
        if smaller(seen.display, kept.display) {
            return out;
        }
        if seen.view != kept.view
            && self
                .display_changed_at
                .is_some_and(|at| now - at <= WITH_THE_DISPLAY)
        {
            // The client's own laying out comes first.
            return out;
        }
        if seen.view == kept.view {
            self.kept = None;
            out.kept_changed = true;
            out.said.push(match self.putting.take() {
                Some(_) => format!("view fit: the 3D view is back at {}", kept.view),
                None => format!("view fit: the 3D view is at {} again by itself", kept.view),
            });
            return out;
        }
        if self.gave_up {
            return out;
        }
        let tries = self.putting.map_or(0, |(_, n)| n);
        if tries >= TRIES {
            self.gave_up = true;
            out.said.push(format!(
                "view fit: the 3D view would not go back to {} after {TRIES} tries; given up until the next login",
                kept.view
            ));
            return out;
        }
        self.putting = Some((kept.view, tries + 1));
        out.act = Act::PutBack(kept.view);
        out
    }
}

/// The kept views in the player's file `text`, by character name; a line that doesn't read is
/// left out.
#[must_use]
pub fn read_kept(text: &str) -> BTreeMap<String, Kept> {
    let Ok(doc) = text.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    let numbers = |v: Option<&toml::Value>| -> Option<Vec<i32>> {
        v?.as_array()?
            .iter()
            .map(|n| n.as_integer().and_then(|n| i32::try_from(n).ok()))
            .collect()
    };
    doc.iter()
        .filter_map(|(name, v)| {
            let t = v.as_table()?;
            let d = numbers(t.get("display"))?;
            let b = numbers(t.get("view"))?;
            match (d.as_slice(), b.as_slice()) {
                ([dw, dh], [x, y, w, h]) => Some((
                    name.clone(),
                    Kept {
                        display: (*dw, *dh),
                        view: ViewBox {
                            x: *x,
                            y: *y,
                            width: *w,
                            height: *h,
                        },
                    },
                )),
                _ => None,
            }
        })
        .collect()
}

/// The player's file holding `kept`, by character name.
#[must_use]
pub fn kept_text(kept: &BTreeMap<String, Kept>) -> String {
    let mut doc = toml::Table::new();
    for (name, k) in kept {
        let mut t = toml::Table::new();
        t.insert(
            "display".to_owned(),
            toml::Value::Array(vec![k.display.0.into(), k.display.1.into()]),
        );
        let b = k.view;
        t.insert(
            "view".to_owned(),
            toml::Value::Array(vec![
                b.x.into(),
                b.y.into(),
                b.width.into(),
                b.height.into(),
            ]),
        );
        doc.insert(name.clone(), toml::Value::Table(t));
    }
    doc.to_string()
}
