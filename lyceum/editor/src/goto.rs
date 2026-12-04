//! Going to a place by its name or its number, and the camera's bookmarks.
//!
//! The Map tab's Go to box takes a landblock (`A9B4`), a cell (`A9B40021`), or a name: a bookmark,
//! a point of interest of the world's database (a town's name, where the portal it names sends),
//! a town or landmark of the world's own places document, or where a portal of the world's
//! database sends who uses it. Every name is the world's own data.
//!
//! A bookmark is the camera as it stood: its landblock, where in it, which way it looked, and the
//! room it was in, if any. The world's bookmarks are kept beside its world file
//! ([`FILE_NAME`]), so they go wherever the world goes.

use std::path::{Path, PathBuf};

use dereth_primitives::Vec3;

use super::{EditorApp, UiAction};

/// The bookmarks' file, beside the world file.
pub const FILE_NAME: &str = "bookmarks.toml";

/// The most matches the Go to box lists.
pub const MOST_MATCHES: usize = 12;

/// The camera as it stood when bookmarked.
#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub name: String,
    pub landblock: u16,
    /// The camera's place in the landblock, meters.
    pub at: Vec3,
    /// Which way it looked, degrees.
    pub yaw: f32,
    pub pitch: f32,
    /// The room it was in, when it was in one.
    pub cell: Option<u16>,
}

/// What a place to go to is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Bookmark,
    /// A town or landmark the world names.
    Town,
    /// Where a portal sends who uses it, named by the portal.
    Portal,
}

/// A place the Go to box can go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub kind: Kind,
    pub landblock: u16,
    /// Landblock meters; a height of NaN stands on the ground.
    pub at: Vec3,
    pub cell: Option<u16>,
    /// The bookmark it is, by its place in the list.
    pub bookmark: Option<usize>,
}

/// The bookmarks file `text` reads as.
///
/// # Errors
/// Text that is not TOML, or a bookmark without its name, landblock or place.
pub fn read(text: &str) -> Result<Vec<Bookmark>, String> {
    let doc: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
    let Some(list) = doc.get("bookmark") else {
        return Ok(Vec::new());
    };
    let list = list
        .as_array()
        .ok_or("bookmark is a list of tables, [[bookmark]]")?;
    let num = |v: &toml::Value| {
        #[allow(clippy::cast_possible_truncation)] // meters and degrees
        v.as_float()
            .or_else(|| v.as_integer().map(|i| i as f64))
            .map(|f| f as f32)
    };
    list.iter()
        .enumerate()
        .map(|(i, b)| {
            let missing = |what: &str| format!("bookmark {} has no {what}", i + 1);
            let name = b
                .get("name")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| missing("name"))?;
            let landblock = b
                .get("landblock")
                .and_then(toml::Value::as_str)
                .and_then(|s| u16::from_str_radix(s, 16).ok())
                .ok_or_else(|| missing("landblock, as \"A9B4\""))?;
            let at: Vec<f32> = b
                .get("at")
                .and_then(toml::Value::as_array)
                .map(|a| a.iter().filter_map(num).collect())
                .unwrap_or_default();
            let [x, y, z] = at[..] else {
                return Err(missing("place, as at = [x, y, z]"));
            };
            Ok(Bookmark {
                name: name.to_owned(),
                landblock,
                at: Vec3::new(x, y, z),
                yaw: b.get("yaw").and_then(num).unwrap_or(0.0),
                pitch: b.get("pitch").and_then(num).unwrap_or(0.0),
                cell: b
                    .get("cell")
                    .and_then(toml::Value::as_str)
                    .and_then(|s| u16::from_str_radix(s, 16).ok()),
            })
        })
        .collect()
}

/// The bookmarks file's text for `bookmarks`, one table each.
#[must_use]
pub fn to_text(bookmarks: &[Bookmark]) -> String {
    let mut out = String::from("# The world's camera bookmarks, kept by Lyceum.\n");
    for b in bookmarks {
        let name = toml::Value::String(b.name.clone());
        out.push_str(&format!(
            "\n[[bookmark]]\nname = {name}\nlandblock = \"{:04X}\"\nat = [{:.2}, {:.2}, {:.2}]\nyaw = {:.1}\npitch = {:.1}\n",
            b.landblock, b.at.x, b.at.y, b.at.z, b.yaw, b.pitch
        ));
        if let Some(c) = b.cell {
            out.push_str(&format!("cell = \"{c:04X}\"\n"));
        }
    }
    out
}

/// What `text` names by its number: a landblock (`A9B4`), or a cell of one (`A9B40021`); either
/// may start `0x`. A landblock's own id, `A9B4FFFF`, is the landblock.
#[must_use]
pub fn parse_id(text: &str) -> Option<(u16, Option<u16>)> {
    let t = text.trim();
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match t.len() {
        4 => Some((u16::from_str_radix(t, 16).ok()?, None)),
        8 => {
            let id = u32::from_str_radix(t, 16).ok()?;
            let lb = u16::try_from(id >> 16).ok()?;
            let cell = u16::try_from(id & 0xFFFF).ok()?;
            Some((lb, (cell != 0xFFFF && cell != 0xFFFE).then_some(cell)))
        }
        _ => None,
    }
}

/// The landblock and its meters a point of the world map stands at: `ew` and `ns` as the map
/// measures them (meters from the world's corner over 240, less 101.95). `None` off the world.
#[must_use]
pub fn landblock_of_map(ew: f64, ns: f64) -> Option<(u16, Vec3)> {
    let meters = |c: f64| (c + 101.95) * 240.0;
    let (east, north) = (meters(ew), meters(ns));
    let block = |m: f64| {
        let b = (m / 192.0).floor();
        (0.0..255.0).contains(&b).then_some(b)
    };
    let (bx, by) = (block(east)?, block(north)?);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..255
    let lb = ((bx as u16) << 8) | by as u16;
    #[allow(clippy::cast_possible_truncation)] // within a landblock
    let at = Vec3::new(
        (east - bx * 192.0) as f32,
        (north - by * 192.0) as f32,
        f32::NAN,
    );
    Some((lb, at))
}

/// The places among `places` whose names hold `query`, ignoring case, at most [`MOST_MATCHES`]:
/// those that start with it first, then bookmarks, towns and portals, then by name.
#[must_use]
pub fn find<'a>(query: &str, places: &'a [Place]) -> Vec<&'a Place> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, &Place)> = places
        .iter()
        .filter_map(|p| {
            let name = p.name.to_lowercase();
            name.contains(&q).then(|| (!name.starts_with(&q), p))
        })
        .collect();
    found.sort_by(|a, b| {
        (a.0, a.1.kind, a.1.name.to_lowercase()).cmp(&(b.0, b.1.kind, b.1.name.to_lowercase()))
    });
    found.dedup_by(|a, b| a.1.name == b.1.name && a.1.kind == b.1.kind);
    found
        .into_iter()
        .take(MOST_MATCHES)
        .map(|(_, p)| p)
        .collect()
}

/// The world database's points of interest, `points` (each name and the class of the portal
/// whose destination it is), where those portals send, as `facts` says of each class: towns.
pub fn point_places(
    points: &std::collections::BTreeMap<String, u32>,
    facts: impl Fn(u32) -> Option<lyceum_foundry::sql_ids::WeenieFacts>,
) -> Vec<Place> {
    points
        .iter()
        .filter_map(|(name, class)| {
            let mut p = portal_places([&facts(*class)?]).pop()?;
            name.clone_into(&mut p.name);
            p.kind = Kind::Town;
            Some(p)
        })
        .collect()
}

/// The places portals send who uses them: each portal of `facts` with a destination, named by
/// the portal, outdoors where its weenie says, else in the middle of its landblock.
pub fn portal_places<'a>(
    facts: impl IntoIterator<Item = &'a lyceum_foundry::sql_ids::WeenieFacts>,
) -> Vec<Place> {
    const PORTAL_KIND: u32 = 7;
    facts
        .into_iter()
        .filter(|f| f.kind == Some(PORTAL_KIND))
        .filter_map(|f| {
            let to = f.destination?;
            let name = f.name.as_deref()?.trim();
            (!name.is_empty()).then_some(())?;
            let landblock = u16::try_from(to >> 16).ok()?;
            let cell = u16::try_from(to & 0xFFFF).ok().filter(|c| *c >= 0x0100);
            let at = f
                .destination_at
                .map_or(Vec3::new(96.0, 96.0, f32::NAN), |[x, y, z]| {
                    Vec3::new(x, y, z)
                });
            Some(Place {
                name: name.to_owned(),
                kind: Kind::Portal,
                landblock,
                at,
                cell,
                bookmark: None,
            })
        })
        .collect()
}

/// What the Map tab keeps of its Go to box and its bookmarks between frames.
#[derive(Debug, Default)]
pub struct GotoView {
    /// What is typed in the Go to box.
    pub query: String,
    /// The name being typed for a new bookmark.
    pub naming: String,
    /// The world's bookmarks, and the file they are kept in.
    pub bookmarks: Vec<Bookmark>,
    pub file: Option<PathBuf>,
    /// Why the file could not be read or written, while it could not.
    pub problem: Option<String>,
}

impl GotoView {
    /// The bookmarks of the world whose file is `world`, read from beside it.
    #[must_use]
    pub fn of_world(world: &Path) -> Self {
        let file = world.with_file_name(FILE_NAME);
        let (bookmarks, problem) = match std::fs::read_to_string(&file) {
            Ok(text) => match read(&text) {
                Ok(b) => (b, None),
                Err(e) => (Vec::new(), Some(format!("{}: {e}", file.display()))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(e) => (Vec::new(), Some(format!("{}: {e}", file.display()))),
        };
        Self {
            bookmarks,
            file: Some(file),
            problem,
            ..Self::default()
        }
    }

    /// Write the bookmarks to their file: none takes the file away.
    fn save(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        let done = if self.bookmarks.is_empty() {
            match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            std::fs::write(file, to_text(&self.bookmarks))
        };
        self.problem = done.err().map(|e| format!("{}: {e}", file.display()));
    }
}

impl EditorApp {
    /// Every place the Go to box can go to: the bookmarks, the towns and landmarks the world
    /// names, and where its portals send.
    fn places(&self) -> Vec<Place> {
        let mut out: Vec<Place> = self
            .goto
            .bookmarks
            .iter()
            .enumerate()
            .map(|(i, b)| Place {
                name: b.name.clone(),
                kind: Kind::Bookmark,
                landblock: b.landblock,
                at: b.at,
                cell: b.cell,
                bookmark: Some(i),
            })
            .collect();
        out.extend(point_places(self.session.points_of_interest(), |c| {
            self.session.class_facts(c)
        }));
        out.extend(self.towns.named().into_iter().filter_map(|(name, ew, ns)| {
            let (landblock, at) = landblock_of_map(ew, ns)?;
            Some(Place {
                name,
                kind: Kind::Town,
                landblock,
                at,
                cell: None,
                bookmark: None,
            })
        }));
        let mut portals: Vec<&lyceum_foundry::sql_ids::WeenieFacts> =
            self.session.server_weenies().values().collect();
        let packs = self.session.pack_weenies();
        portals.extend(packs.values());
        out.extend(portal_places(portals));
        out
    }

    /// Go to `place`: a bookmark's view as it was kept, else the camera looking down at it.
    pub(super) fn go_to_place(&mut self, place: &Place) {
        if let Some(b) = place
            .bookmark
            .and_then(|i| self.goto.bookmarks.get(i))
            .cloned()
        {
            self.go_to_view(&b);
            return;
        }
        let mut at = place.at;
        if at.z.is_nan() {
            at.z = self
                .session
                .ground(place.landblock, at.x, at.y)
                .unwrap_or(0.0);
        }
        match place.cell {
            Some(cell) => self.go_to(place.landblock, at, Some(cell), 12.0),
            None => self.go_to(place.landblock, at, None, 60.0),
        }
    }

    /// The camera put as bookmark `b` keeps it.
    fn go_to_view(&mut self, b: &Bookmark) {
        if self.walking {
            let _ = self.set_walking(false);
        }
        self.rooms.clear();
        match b.cell {
            Some(_) => self.dungeon_block = Some(b.landblock),
            None => {
                self.dungeon_block = None;
                self.in_dungeon = false;
            }
        }
        let o = lyceum_foundry::pick::block_origin(b.landblock);
        let mut c = crate::camera::FlyCamera::new(
            Vec3::new(o.x + b.at.x, o.y + b.at.y, o.z + b.at.z),
            b.yaw.to_radians(),
            b.pitch.to_radians(),
        );
        c.speed = self.camera.speed;
        self.camera = c;
    }

    /// Go to what `text` names: a landblock or a cell by its number, else the first place whose
    /// name holds it. False when it names nothing.
    pub(super) fn go_to_text(&mut self, text: &str) -> bool {
        if let Some((lb, cell)) = parse_id(text) {
            match cell {
                Some(c) if c >= lyceum_foundry::cells::FIRST_CELL => {
                    let _ = self.fly_into_cell(lb, c);
                }
                _ => {
                    let z = self.session.ground(lb, 96.0, 96.0).unwrap_or(0.0);
                    self.go_to(lb, Vec3::new(96.0, 96.0, z), None, 90.0);
                }
            }
            return true;
        }
        let places = self.places();
        let Some(place) = find(text, &places).first().map(|p| (*p).clone()) else {
            return false;
        };
        self.go_to_place(&place);
        true
    }

    /// The camera as it stands kept as bookmark `name`, and the bookmarks saved.
    pub(super) fn add_bookmark(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let p = self.camera.position;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in the world
        let lb = {
            let (bx, by) = ((p.x / 192.0).floor(), (p.y / 192.0).floor());
            ((bx.clamp(0.0, 254.0) as u16) << 8) | by.clamp(0.0, 254.0) as u16
        };
        let o = lyceum_foundry::pick::block_origin(lb);
        let cell = self
            .dungeon_block
            .filter(|d| *d == lb)
            .and_then(|_| {
                self.session
                    .cell_at(lb, Vec3::new(p.x - o.x, p.y - o.y, p.z - o.z))
            })
            .map(|(c, _)| c);
        let b = Bookmark {
            name: name.to_owned(),
            landblock: lb,
            at: Vec3::new(p.x - o.x, p.y - o.y, p.z - o.z),
            yaw: self.camera.yaw.to_degrees(),
            pitch: self.camera.pitch.to_degrees(),
            cell,
        };
        match self.goto.bookmarks.iter_mut().find(|x| x.name == b.name) {
            Some(same) => *same = b,
            None => self.goto.bookmarks.push(b),
        }
        self.goto.save();
    }

    /// Bookmark `i` taken away, and the bookmarks saved.
    pub(super) fn remove_bookmark(&mut self, i: usize) {
        if i < self.goto.bookmarks.len() {
            self.goto.bookmarks.remove(i);
            self.goto.save();
        }
    }

    /// The Map tab's Go to box and its bookmarks.
    pub(super) fn goto_bar(&mut self, ui: &mut egui::Ui, out: &mut Vec<UiAction>) {
        let t = self.text.table();
        let mut matches: Vec<Place> = Vec::new();
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.goto.query)
                    .hint_text(t.get("goto.hint"))
                    .desired_width(200.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                out.push(UiAction::GoToText(self.goto.query.clone()));
            }
            if r.has_focus() || !self.goto.query.is_empty() {
                let places = self.places();
                matches = find(&self.goto.query, &places)
                    .into_iter()
                    .cloned()
                    .collect();
            }
            egui::containers::menu::MenuButton::new(t.get("goto.bookmarks")).ui(ui, |ui| {
                for (i, b) in self.goto.bookmarks.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(&b.name).clicked() {
                            out.push(UiAction::GoToPlace(Place {
                                name: b.name.clone(),
                                kind: Kind::Bookmark,
                                landblock: b.landblock,
                                at: b.at,
                                cell: b.cell,
                                bookmark: Some(i),
                            }));
                            ui.close();
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text(t.get("goto.remove_tip"))
                            .clicked()
                        {
                            out.push(UiAction::RemoveBookmark(i));
                        }
                    });
                }
                if !self.goto.bookmarks.is_empty() {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.goto.naming)
                            .hint_text(t.get("goto.name_hint"))
                            .desired_width(140.0),
                    );
                    if ui
                        .add_enabled(
                            !self.goto.naming.trim().is_empty(),
                            egui::Button::new(t.get("goto.add")),
                        )
                        .clicked()
                    {
                        out.push(UiAction::AddBookmark(std::mem::take(&mut self.goto.naming)));
                        ui.close();
                    }
                });
            });
        });
        if let Some(p) = &self.goto.problem {
            ui.colored_label(egui::Color32::from_rgb(230, 120, 80), p);
        }
        for p in &matches {
            let kind = match p.kind {
                Kind::Bookmark => t.get("goto.kind_bookmark"),
                Kind::Town => t.get("goto.kind_town"),
                Kind::Portal => t.get("goto.kind_portal"),
            };
            let text = format!("{}  {kind}  {:04X}", p.name, p.landblock);
            if ui.selectable_label(false, text).clicked() {
                out.push(UiAction::GoToPlace(p.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's Go to box and bookmarks)
    use super::*;

    fn place(name: &str, kind: Kind) -> Place {
        Place {
            name: name.into(),
            kind,
            landblock: 0xA9B4,
            at: Vec3::new(1.0, 2.0, 3.0),
            cell: None,
            bookmark: None,
        }
    }

    /// Bookmarks are written as text and read back the same, a room among them; a file without
    /// bookmarks is none, and one missing a bookmark's place says which.
    #[test]
    fn bookmarks_are_written_and_read_back_as_they_were() {
        let b = vec![
            Bookmark {
                name: "Holtburg \"gate\"".into(),
                landblock: 0xA9B4,
                at: Vec3::new(24.5, 30.25, 61.0),
                yaw: 30.0,
                pitch: -20.5,
                cell: None,
            },
            Bookmark {
                name: "crypt".into(),
                landblock: 0x01D9,
                at: Vec3::new(10.0, 20.0, -6.0),
                yaw: 0.0,
                pitch: 0.0,
                cell: Some(0x0102),
            },
        ];
        assert_eq!(read(&to_text(&b)).unwrap(), b);
        assert_eq!(read("").unwrap(), []);
        assert_eq!(
            read("[[bookmark]]\nname = \"x\"\nlandblock = \"A9B4\"\n"),
            Err("bookmark 1 has no place, as at = [x, y, z]".into())
        );
    }

    /// A landblock and a cell are taken by their numbers, with or without 0x; a landblock's own
    /// id is the landblock; anything else is no number.
    #[test]
    fn a_landblock_or_a_cell_is_taken_by_its_number() {
        assert_eq!(parse_id("A9B4"), Some((0xA9B4, None)));
        assert_eq!(parse_id(" 0xa9b4 "), Some((0xA9B4, None)));
        assert_eq!(parse_id("A9B40021"), Some((0xA9B4, Some(0x0021))));
        assert_eq!(parse_id("0x01D90102"), Some((0x01D9, Some(0x0102))));
        assert_eq!(parse_id("A9B4FFFF"), Some((0xA9B4, None)));
        for none in ["Holtburg", "A9B", "A9B4002", "G9B4"] {
            assert_eq!(parse_id(none), None, "{none}");
        }
    }

    /// A name matches whatever holds what is typed, any case; those that start with it come
    /// first, then bookmarks before towns before portals; a place named twice alike is listed once.
    #[test]
    fn names_that_start_with_what_is_typed_come_first() {
        let places = [
            place("Shoushi Portal", Kind::Portal),
            place("Holtburg", Kind::Town),
            place("Portal to Holtburg", Kind::Portal),
            place("Holtburg", Kind::Town),
            place("holtburg gate", Kind::Bookmark),
        ];
        let names: Vec<(&str, Kind)> = find("HOLT", &places)
            .iter()
            .map(|p| (p.name.as_str(), p.kind))
            .collect();
        assert_eq!(
            names,
            [
                ("holtburg gate", Kind::Bookmark),
                ("Holtburg", Kind::Town),
                ("Portal to Holtburg", Kind::Portal),
            ]
        );
        assert!(find("  ", &places).is_empty());
    }

    /// A point of the world map is the landblock it stands in and its meters there: the map's
    /// middle, 0, 0, is the world's middle; the world's corners are its first and last landblocks;
    /// off the world is nowhere.
    #[test]
    fn a_point_of_the_map_is_its_landblock_and_meters() {
        let (lb, at) = landblock_of_map(0.0, 0.0).unwrap();
        // 101.95 * 240 = 24,468 meters: landblock 127 (24,384), 84 meters in.
        assert_eq!(lb, 0x7F7F);
        assert!((at.x - 84.0).abs() < 1e-3 && (at.y - 84.0).abs() < 1e-3);
        assert!(at.z.is_nan(), "on the ground");
        assert_eq!(landblock_of_map(-101.9, -101.9).unwrap().0, 0x0000);
        assert_eq!(landblock_of_map(102.0, 102.0).unwrap().0, 0xFEFE);
        assert_eq!(landblock_of_map(-103.0, 0.0), None);
    }

    /// A portal of the database is where it sends who uses it, by its name; a room's cell is
    /// kept; a weenie that is no portal, or sends nowhere, is none.
    #[test]
    fn a_portal_is_the_place_it_sends_to_by_its_name() {
        use lyceum_foundry::sql_ids::WeenieFacts;
        let portal = |name: &str, kind: u32, to: Option<u32>, at: Option<[f32; 3]>| WeenieFacts {
            name: Some(name.into()),
            kind: Some(kind),
            destination: to,
            destination_at: at,
            ..WeenieFacts::default()
        };
        let facts = [
            portal(
                "Holtburg Portal",
                7,
                Some(0xA9B4_0021),
                Some([84.0, 12.0, 94.0]),
            ),
            portal("Crypt Portal", 7, Some(0x01D9_0102), None),
            portal("Drudge", 10, Some(0xA9B4_0021), None),
            portal("Broken Portal", 7, None, None),
        ];
        let places = portal_places(&facts);
        let short: Vec<(&str, u16, Option<u16>, f32)> = places
            .iter()
            .map(|p| (p.name.as_str(), p.landblock, p.cell, p.at.x))
            .collect();
        assert_eq!(
            short,
            [
                ("Holtburg Portal", 0xA9B4, None, 84.0),
                ("Crypt Portal", 0x01D9, Some(0x0102), 96.0)
            ]
        );
    }

    /// A point of interest is a town where the portal it names sends, by the point's own name;
    /// one whose class is no portal with a destination, or no class at all, is none.
    #[test]
    fn a_point_of_interest_is_a_town_where_its_portal_sends() {
        use lyceum_foundry::sql_ids::WeenieFacts;
        let points: std::collections::BTreeMap<String, u32> = [
            ("Holtburg".to_owned(), 42_820),
            ("Nowhere".to_owned(), 1),
            ("Missing".to_owned(), 2),
        ]
        .into_iter()
        .collect();
        let facts = |c: u32| match c {
            42_820 => Some(WeenieFacts {
                name: Some("Holtburg Portal Drop".into()),
                kind: Some(7),
                destination: Some(0xA9B4_0031),
                destination_at: Some([84.0, 7.1, 94.0]),
                ..WeenieFacts::default()
            }),
            1 => Some(WeenieFacts {
                name: Some("A rock".into()),
                kind: Some(1),
                ..WeenieFacts::default()
            }),
            _ => None,
        };
        let places = point_places(&points, facts);
        assert_eq!(places.len(), 1);
        let p = &places[0];
        assert_eq!(
            (p.name.as_str(), p.kind, p.landblock, p.cell),
            ("Holtburg", Kind::Town, 0xA9B4, None)
        );
        assert_eq!((p.at.x, p.at.y, p.at.z), (84.0, 7.1, 94.0));
    }
}
