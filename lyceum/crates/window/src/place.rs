//! Where a window was, kept between starts.

use std::fs::File;
use std::io::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The file it is kept in.
const FILE: &str = "window.json";
/// How high a title bar is on most systems, in points.
const TITLE: f64 = 30.0;
/// How much of its title must be on a display for a person to get hold of the window, in points.
const HOLD: f64 = 80.0;
/// The smallest a window is opened, in points.
const LEAST: f64 = 200.0;

/// A window's place when it neither fills its display nor is put away.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Place {
    /// The corner of its frame on the desktop, in pixels. Some systems tell nobody.
    pub corner: Option<[i32; 2]>,
    /// The size of what is inside the frame, in points of the system's.
    pub size: [f64; 2],
    /// It fills its display.
    pub full: bool,
    /// How many of the system's points one of the interface's is: the person makes it larger or
    /// smaller.
    pub zoom: f32,
}

/// A display on the desktop, in pixels, with the scale the system has there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub corner: [i32; 2],
    pub size: [u32; 2],
    pub scale: f64,
}

impl Place {
    /// The place of a window that was never open.
    pub fn first(size: [f32; 2]) -> Self {
        Self {
            corner: None,
            size: size.map(f64::from),
            full: false,
            zoom: 1.0,
        }
    }

    /// The place kept in a folder, if any is.
    pub fn read(folder: &Path) -> Option<Self> {
        let path = folder.join(FILE);
        let text = std::fs::read_to_string(&path).ok()?;
        match serde_json::from_str(&text) {
            Ok(place) => Some(place),
            Err(e) => {
                tracing::warn!(path = %path.display(), %e, "the window's place can't be read");
                None
            }
        }
    }

    /// Keeps it in a folder. What was kept there before is replaced whole or not at all: the new
    /// one is on the disk before it takes the other's place, or it would be empty when the power
    /// goes.
    pub fn write(&self, folder: &Path) -> Result<(), String> {
        let path = folder.join(FILE);
        let new = folder.join(format!("{FILE}.new"));
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let on_disk = |mut f: File| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        };
        let written = std::fs::create_dir_all(folder)
            .and_then(|()| File::create(&new))
            .and_then(on_disk)
            .and_then(|()| std::fs::rename(&new, &path));
        written.map_err(|e| {
            let _ = std::fs::remove_file(&new);
            format!("{}: {e}", path.display())
        })
    }

    /// The place as far as it can still be had: a display may be gone, or be another. Displays
    /// come with the system's first one first.
    pub fn on(mut self, displays: &[Area]) -> Self {
        self.zoom = if self.zoom.is_finite() {
            self.zoom.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let home = self
            .corner
            .and_then(|corner| displays.iter().find(|d| d.holds(corner, self.size[0])));
        if home.is_none() {
            self.corner = None;
        }
        if let Some(display) = home.or(displays.first()) {
            for (mine, most) in self.size.iter_mut().zip(display.size) {
                let most = (f64::from(most) / display.scale).max(LEAST);
                *mine = if mine.is_finite() {
                    mine.clamp(LEAST, most)
                } else {
                    most
                };
            }
        }
        self
    }
}

impl Area {
    /// The title of a window of this width is on this display, so that a person can take hold of
    /// it.
    fn holds(&self, corner: [i32; 2], width: f64) -> bool {
        let [x, y] = [0, 1].map(|i| f64::from(corner[i]) - f64::from(self.corner[i]));
        let [wide, high] = self.size.map(f64::from);
        let seen = (x + width * self.scale).min(wide) - x.max(0.0);
        // A frame's edge may lie a few pixels outside.
        let top = -TITLE / 2.0 * self.scale;
        seen >= HOLD * self.scale && y >= top && y + TITLE * self.scale <= high
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Area = Area {
        corner: [0, 0],
        size: [1920, 1080],
        scale: 1.0,
    };
    /// To the left of the first, larger and finer.
    const SIDE: Area = Area {
        corner: [-3840, -200],
        size: [3840, 2160],
        scale: 2.0,
    };

    fn at(corner: [i32; 2]) -> Place {
        Place {
            corner: Some(corner),
            size: [1200.0, 800.0],
            full: false,
            zoom: 1.0,
        }
    }

    #[test]
    fn a_place_that_cant_be_kept_leaves_nothing_half_done() {
        let folder = std::env::temp_dir().join(format!("lyceum-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        at([100, 80]).write(&folder).unwrap();
        assert_eq!(Place::read(&folder), Some(at([100, 80])));
        // Something else has the file's place.
        std::fs::remove_file(folder.join(FILE)).unwrap();
        std::fs::create_dir_all(folder.join(FILE).join("in the way")).unwrap();
        assert!(at([1, 1]).write(&folder).is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_window_comes_back_where_it_was_on_any_display() {
        for corner in [[100, 80], [-3000, 300], [-7, 0], [1800, 900], [-3840, -200]] {
            let place = at(corner);
            assert_eq!(place.on(&[HOME, SIDE]), place, "{corner:?}");
        }
    }

    #[test]
    fn one_whose_display_is_gone_or_whose_title_is_out_of_reach_is_placed_by_the_system() {
        assert_eq!(at([-3000, 300]).on(&[HOME]).corner, None);
        for corner in [[100, 1075], [100, -60], [1890, 100], [-1190, 100]] {
            assert_eq!(at(corner).on(&[HOME]).corner, None, "{corner:?}");
        }
    }

    #[test]
    fn it_is_no_larger_than_its_display_and_never_a_speck() {
        let mut place = at([-3000, 300]);
        place.size = [5000.0, 10.0];
        assert_eq!(place.on(&[HOME, SIDE]).size, [1920.0, LEAST]);
        assert_eq!(place.on(&[HOME]).size, [1920.0, LEAST]);
        place.size = [f64::NAN, 700.0];
        place.zoom = f32::NAN;
        let mended = place.on(&[HOME]);
        assert_eq!((mended.size, mended.zoom), ([1920.0, 700.0], 1.0));
    }

    #[test]
    fn a_place_is_kept_and_a_broken_file_is_none() -> Result<(), String> {
        let own = std::env::temp_dir().join(format!("lyceum-window-place-{}", std::process::id()));
        let folder = own.join("deep");
        assert_eq!(Place::read(&folder), None);
        let mut place = at([-20, 30]);
        place.write(&folder)?;
        (place.full, place.zoom) = (true, 1.25);
        place.write(&folder)?;
        assert_eq!(Place::read(&folder), Some(place));
        std::fs::write(folder.join(FILE), "{\"corner\":[1").map_err(|e| e.to_string())?;
        assert_eq!(Place::read(&folder), None);
        std::fs::remove_dir_all(&own).map_err(|e| e.to_string())
    }
}
