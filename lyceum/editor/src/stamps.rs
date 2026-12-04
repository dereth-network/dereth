//! The terrain tool's stamps: a rectangle of the land picked by dragging over it, copied with what
//! stands on it (and its spawns, when asked), and put down where the pointer is, its ghost drawn
//! there first, turned in quarter turns. Clone copies and goes straight to putting it down. A
//! stamp can be kept by name in the editor's library, a folder of small packs, and taken from it
//! again.

use std::path::PathBuf;

use dereth_desktop::Product as _;

use dereth_primitives::frame::localtoglobal;
use dereth_primitives::{Frame, Vec3};
use lyceum_foundry::pick;
use lyceum_foundry::stamp::Stamp;

use super::panels::mark;
use super::{EditorApp, UiAction};
use crate::view::View;

/// The library's folder, in the editor's settings folder.
pub const LIBRARY: &str = "stamps";

/// What the stamps do with the pointer in the terrain tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StampMode {
    /// Nothing: the brush paints.
    #[default]
    Off,
    /// A drag picks the area to copy.
    Selecting,
    /// The stamp's ghost follows the pointer, and a click puts it down.
    Pasting,
}

/// The stamps' state between frames.
#[derive(Debug, Default)]
pub struct StampView {
    pub mode: StampMode,
    /// Where the drag picking the area began, and the area picked: two opposite grid points.
    pub start: Option<(u32, u32)>,
    pub area: Option<((u32, u32), (u32, u32))>,
    /// The stamp copied or taken from the library, and its quarter turns.
    pub clip: Option<Stamp>,
    pub turns: u32,
    /// Whether a copy takes the spawns too.
    pub spawns: bool,
    /// The name a stamp is kept under, being typed.
    pub name: String,
    /// The library's folder and the stamps in it, by name.
    pub dir: Option<PathBuf>,
    pub names: Vec<String>,
    pub problem: Option<String>,
}

impl StampView {
    /// The stamps with the library in `dir` (none: the editor's settings folder's).
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        let dir = dir.or_else(|| {
            dereth_desktop::folders::default_settings_dir(crate::Lyceum::SETTINGS_DIR_NAME)
                .map(|d| d.join(LIBRARY))
        });
        let mut v = Self {
            dir,
            ..Self::default()
        };
        v.list();
        v
    }

    /// Read the library's names again.
    fn list(&mut self) {
        self.names = self
            .dir
            .as_ref()
            .and_then(|d| std::fs::read_dir(d).ok())
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| e.path().join(lyceum_foundry::stamp::HEAD).is_file())
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .collect();
        self.names.sort();
    }

    /// The stamp as it is put down: turned.
    #[must_use]
    pub fn turned(&self) -> Option<Stamp> {
        self.clip.as_ref().map(|s| s.turned(self.turns))
    }
}

/// A name as a folder of the library takes it: letters, digits, spaces, `-` and `_`, trimmed.
#[must_use]
pub fn folder_name(name: &str) -> Option<String> {
    let n: String = name
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect();
    let n = n.trim().to_owned();
    (!n.is_empty()).then_some(n)
}

/// The words the ghost shows of the buildings `buried` (by landblock) it would cover: how many,
/// and where. None for none.
#[must_use]
pub fn buried_words(t: &crate::text::Table, buried: &[(u16, usize)]) -> Option<String> {
    let mut blocks: Vec<String> = buried.iter().map(|(lb, _)| format!("{lb:04X}")).collect();
    blocks.dedup();
    match buried.len() {
        0 => None,
        1 => Some(t.fill("stamp.buries_one", &[("at", &blocks.join(", "))])),
        n => Some(t.fill("stamp.buries_n", &[("n", &n), ("at", &blocks.join(", "))])),
    }
}

/// The south-west corner a stamp `w` by `h` steps is put down at to be centered on grid point
/// `at`, kept on the world.
#[must_use]
pub fn centered(at: (u32, u32), w: u32, h: u32) -> (u32, u32) {
    (at.0.saturating_sub(w / 2), at.1.saturating_sub(h / 2))
}

impl EditorApp {
    /// The grid point nearest the ground under pointer `p`.
    fn pointer_vertex(&mut self, p: (f32, f32)) -> Option<(u32, u32)> {
        let (lb, at) = self.ground_at(p)?;
        let o = pick::block_origin(lb);
        Some(lyceum_foundry::brush::vertex_at(
            &self.session.grid(),
            o.x + at.x,
            o.y + at.y,
        ))
    }

    /// The pointer in the terrain tool while the stamps have it: a drag picks the area; a click
    /// puts the stamp down, centered on the pointer, as one step of the history.
    pub(super) fn stamp_pointer(&mut self, p: (f32, f32)) -> Result<(), String> {
        let Some(v) = self.pointer_vertex(p) else {
            return Ok(());
        };
        match self.stamps.mode {
            super::StampMode::Off => Ok(()),
            super::StampMode::Selecting => {
                if self.input.pressed {
                    self.stamps.start = Some(v);
                    self.stamps.area = Some((v, v));
                } else if self.input.down {
                    if let Some(s) = self.stamps.start {
                        self.stamps.area = Some((s, v));
                    }
                }
                Ok(())
            }
            super::StampMode::Pasting => {
                if !self.input.pressed {
                    return Ok(());
                }
                self.paste_stamp_at(v)
            }
        }
    }

    /// The stamp put down centered on grid point `at`.
    pub(super) fn paste_stamp_at(&mut self, at: (u32, u32)) -> Result<(), String> {
        let stamp = self
            .stamps
            .turned()
            .ok_or_else(|| self.say("stamp.nothing"))?;
        let corner = centered(at, stamp.w, stamp.h);
        let applied = stamp
            .paste(&mut self.session, corner)
            .map_err(|e| e.to_string())?;
        self.after(&applied.touched)
    }

    /// The area picked copied, and with `clone` the stamp's ghost straight to the pointer.
    pub(super) fn copy_stamp(&mut self, clone: bool) -> Result<(), String> {
        let (a, b) = self.stamps.area.ok_or_else(|| self.say("stamp.no_area"))?;
        self.stamps.clip = Some(Stamp::copy(&self.session, a, b, self.stamps.spawns));
        self.stamps.turns = 0;
        if clone {
            self.stamps.mode = super::StampMode::Pasting;
            self.mode = super::Mode::Terrain;
        }
        Ok(())
    }

    /// The stamp held kept in the library as `name`.
    pub(super) fn save_stamp(&mut self, name: &str) -> Result<(), String> {
        let stamp = self
            .stamps
            .turned()
            .ok_or_else(|| self.say("stamp.nothing"))?;
        let folder = folder_name(name).ok_or_else(|| self.say("stamp.bad_name"))?;
        let dir = self
            .stamps
            .dir
            .clone()
            .ok_or_else(|| self.say("stamp.no_library"))?
            .join(&folder);
        stamp
            .write(&dir, &folder)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        self.stamps.list();
        Ok(())
    }

    /// The library's stamp `name` held, and its ghost to the pointer.
    pub(super) fn load_stamp(&mut self, name: &str) -> Result<(), String> {
        let dir = self
            .stamps
            .dir
            .clone()
            .ok_or_else(|| self.say("stamp.no_library"))?
            .join(name);
        let stamp = Stamp::read(&dir)?;
        self.stamps.clip = Some(stamp);
        self.stamps.turns = 0;
        self.stamps.mode = super::StampMode::Pasting;
        self.mode = super::Mode::Terrain;
        Ok(())
    }

    /// The library's stamp `name` taken away.
    pub(super) fn delete_stamp(&mut self, name: &str) -> Result<(), String> {
        let Some(dir) = self.stamps.dir.clone() else {
            return Ok(());
        };
        let dir = dir.join(name);
        if dir.join(lyceum_foundry::stamp::HEAD).is_file() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        self.stamps.list();
        Ok(())
    }

    /// The terrain tool's stamps section.
    pub(super) fn stamps_panel(&mut self, ui: &mut egui::Ui, out: &mut Vec<UiAction>) {
        let t = self.text.table();
        ui.separator();
        ui.strong(t.get("stamp.title"));
        let mode = self.stamps.mode;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(mode == super::StampMode::Selecting, t.get("stamp.select"))
                .on_hover_text(t.get("stamp.select_tip"))
                .clicked()
            {
                out.push(UiAction::StampMode(
                    if mode == super::StampMode::Selecting {
                        super::StampMode::Off
                    } else {
                        super::StampMode::Selecting
                    },
                ));
            }
            let area = self.stamps.area.is_some();
            if ui
                .add_enabled(area, egui::Button::new(t.get("stamp.copy")))
                .clicked()
            {
                out.push(UiAction::StampCopy(false));
            }
            if ui
                .add_enabled(area, egui::Button::new(t.get("stamp.clone")))
                .on_hover_text(t.get("stamp.clone_tip"))
                .clicked()
            {
                out.push(UiAction::StampCopy(true));
            }
            ui.checkbox(&mut self.stamps.spawns, t.get("stamp.spawns"));
        });
        if let Some((a, b)) = self.stamps.area {
            let (w, h) = (a.0.abs_diff(b.0) + 1, a.1.abs_diff(b.1) + 1);
            ui.weak(t.fill("stamp.area", &[("w", &w), ("h", &h)]));
        }
        let held = self.stamps.clip.is_some();
        ui.horizontal_wrapped(|ui| {
            let pasting = mode == super::StampMode::Pasting;
            if ui
                .add_enabled(
                    held,
                    egui::Button::selectable(pasting, t.get("stamp.paste")),
                )
                .clicked()
            {
                out.push(UiAction::StampMode(if pasting {
                    super::StampMode::Off
                } else {
                    super::StampMode::Pasting
                }));
            }
            if ui
                .add_enabled(held, egui::Button::new(t.get("stamp.turn")))
                .on_hover_text(t.get("stamp.turn_tip"))
                .clicked()
            {
                out.push(UiAction::StampTurn);
            }
            if let Some(s) = self.stamps.turned() {
                ui.weak(t.fill(
                    "stamp.held",
                    &[
                        ("w", &(s.w + 1)),
                        ("h", &(s.h + 1)),
                        ("statics", &s.statics.len()),
                        ("spawns", &s.spawns.len()),
                    ],
                ));
            }
        });
        if mode == super::StampMode::Pasting {
            ui.weak(t.get("stamp.pasting_hint"));
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.stamps.name)
                    .hint_text(t.get("stamp.name_hint"))
                    .desired_width(140.0),
            );
            let can = held && folder_name(&self.stamps.name).is_some();
            if ui
                .add_enabled(can, egui::Button::new(t.get("stamp.save")))
                .clicked()
            {
                out.push(UiAction::StampSave(std::mem::take(&mut self.stamps.name)));
            }
        });
        if let Some(p) = &self.stamps.problem {
            ui.colored_label(egui::Color32::from_rgb(230, 120, 80), p);
        }
        if !self.stamps.names.is_empty() {
            ui.label(t.get("stamp.library"));
            for name in &self.stamps.names {
                ui.horizontal(|ui| {
                    if ui.button(name).clicked() {
                        out.push(UiAction::StampLoad(name.clone()));
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text(t.get("stamp.delete_tip"))
                        .clicked()
                    {
                        out.push(UiAction::StampDelete(name.clone()));
                    }
                });
            }
        }
    }

    /// The outline of the rectangle of grid points between `a` and `b` on the ground.
    fn outline(
        &self,
        painter: &egui::Painter,
        view: &View,
        a: (u32, u32),
        b: (u32, u32),
        color: egui::Color32,
    ) {
        let g = self.session.grid().vertex_spacing();
        let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let mut ring: Vec<(u32, u32)> = Vec::new();
        ring.extend((x0..=x1).map(|x| (x, y0)));
        ring.extend((y0..=y1).map(|y| (x1, y)));
        ring.extend((x0..=x1).rev().map(|x| (x, y1)));
        ring.extend((y0..=y1).rev().map(|y| (x0, y)));
        let points: Vec<Option<egui::Pos2>> = ring
            .iter()
            .map(|&(x, y)| {
                let z = self.session.vertex(x, y)?.z + 0.3;
                #[allow(clippy::cast_precision_loss)] // grid points
                let at = Vec3::new(x as f32 * g, y as f32 * g, z);
                view.project(at).map(|s| egui::pos2(s.0, s.1))
            })
            .collect();
        for w in points.windows(2) {
            if let [Some(p), Some(q)] = w {
                painter.line_segment([*p, *q], egui::Stroke::new(2.0, color));
            }
        }
    }

    /// The stamps' marks in the world view: the area being picked, or the stamp's ghost where a
    /// click would put it down, its footprint and its statics' edges.
    pub(super) fn stamp_marks(
        &mut self,
        painter: &egui::Painter,
        view: &View,
        pointer: (f32, f32),
    ) {
        const AREA: egui::Color32 = egui::Color32::from_rgb(120, 200, 255);
        const GHOST: egui::Color32 = egui::Color32::from_rgba_premultiplied(200, 220, 255, 170);
        match self.stamps.mode {
            super::StampMode::Off => {}
            super::StampMode::Selecting => {
                if let Some((a, b)) = self.stamps.area {
                    self.outline(painter, view, a, b, AREA);
                }
            }
            super::StampMode::Pasting => {
                let (Some(stamp), Some(v)) = (self.stamps.turned(), self.pointer_vertex(pointer))
                else {
                    return;
                };
                let corner = centered(v, stamp.w, stamp.h);
                let buried = stamp.buried(&self.session, corner);
                self.outline(
                    painter,
                    view,
                    corner,
                    (corner.0 + stamp.w, corner.1 + stamp.h),
                    if buried.is_empty() { GHOST } else { mark::WARN },
                );
                // What it would bury, beside the pointer: a click still puts it down.
                if let Some(w) = buried_words(&self.text.table(), &buried) {
                    let scale = self.gui.scale();
                    let at = egui::pos2(pointer.0 / scale + 16.0, pointer.1 / scale + 16.0);
                    egui::Area::new(egui::Id::new("stamp ghost"))
                        .order(egui::Order::Tooltip)
                        .fixed_pos(at)
                        .fade_in(false)
                        .interactable(false)
                        .show(painter.ctx(), |ui| {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.set_max_width(280.0);
                                ui.colored_label(mark::WARN, w);
                            });
                        });
                }
                let g = self.session.grid().vertex_spacing();
                #[allow(clippy::cast_precision_loss)] // a grid point
                let (cx, cy) = (corner.0 as f32 * g, corner.1 as f32 * g);
                let stroke = egui::Stroke::new(1.0, GHOST);
                for st in &stamp.statics {
                    let (x, y) = (cx + st.at[0], cy + st.at[1]);
                    let ground = lyceum_foundry::brush::vertex_at(&self.session.grid(), x, y);
                    let z = self.session.vertex(ground.0, ground.1).map_or(0.0, |v| v.z) + st.above;
                    let frame = Frame::new(Vec3::new(x, y, z), st.rotation);
                    let edges = self.ghost_edges(st.model);
                    for (a, b) in edges.iter() {
                        let (Some(p), Some(q)) = (
                            view.project(localtoglobal(&frame, *a)),
                            view.project(localtoglobal(&frame, *b)),
                        ) else {
                            continue;
                        };
                        painter.line_segment([egui::pos2(p.0, p.1), egui::pos2(q.0, q.1)], stroke);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's stamps)
    use super::*;

    /// A stamp is centered on the pointer's vertex, kept on the world at its south-west edge.
    #[test]
    fn a_stamp_is_centered_on_the_pointer_and_kept_on_the_world() {
        assert_eq!(centered((100, 50), 4, 3), (98, 49));
        assert_eq!(centered((1, 0), 6, 6), (0, 0));
    }

    /// The ghost names the buildings a paste would bury: one, or how many, and in which
    /// landblocks; none says nothing.
    #[test]
    fn the_ghost_names_the_buildings_a_paste_would_bury() {
        let text = crate::text::Text::built_in();
        let t = text.table();
        assert_eq!(buried_words(&t, &[]), None);
        assert_eq!(
            buried_words(&t, &[(0xA9B4, 2)]).as_deref(),
            Some("Covers a building at A9B4. A click puts it down anyway.")
        );
        assert_eq!(
            buried_words(&t, &[(0xA9B4, 0), (0xA9B4, 3), (0xA9B5, 1)]).as_deref(),
            Some("Covers 3 buildings at A9B4, A9B5. A click puts it down anyway.")
        );
    }

    /// A stamp's name becomes its folder's: what a folder name can't hold is left out, and a name
    /// of nothing else is none.
    #[test]
    fn a_stamps_name_is_its_folders() {
        assert_eq!(
            folder_name("  Gate of Holtburg "),
            Some("Gate of Holtburg".into())
        );
        assert_eq!(folder_name("road/fork: east"), Some("roadfork east".into()));
        assert_eq!(folder_name(" ../ "), None);
    }
}
