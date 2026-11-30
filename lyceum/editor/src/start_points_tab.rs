//! The Starting Areas tab in a world repository that starts its characters at its `Start:` points
//! ([`lyceum_foundry::start_points`]): each area the points of one name, each point a spot, changed
//! as rows of the layer being edited. A spot more is a point more where the camera stands, facing
//! its way; a new name is a new area; a spot is taken away, but not the world's last. The table's
//! starter-area rows, which such a world doesn't serve, aren't shown.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use dereth_primitives::{Quat, Vec3};
use lyceum_foundry::edit::Op;
use lyceum_foundry::repo_world::WorldStart;
use lyceum_foundry::start_points;
use lyceum_foundry::starter_areas::{self, Refused};

use super::EditorApp;

/// Which screen the Starting Areas tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The character-creation table's starter areas.
    Table,
    /// The world repository's `Start:` points.
    StartPoints,
}

/// The screen for a world edited as a repository's layer (`repository`) whose `Start:` points are
/// `starts`: its points, when it has any; else the table's starter areas.
#[must_use]
pub fn screen(repository: bool, starts: &[WorldStart]) -> Screen {
    if repository && !starts.is_empty() {
        Screen::StartPoints
    } else {
        Screen::Table
    }
}

impl EditorApp {
    /// Show the tab's `Start:` points, when the world has them: whether it did.
    pub(super) fn start_points_shown(&mut self, ui: &mut egui::Ui) -> bool {
        let starts = self.live_starts();
        if screen(self.session.mirror().is_some(), &starts) != Screen::StartPoints {
            return false;
        }
        self.start_points_tab(ui, &starts);
        true
    }

    /// The `Start:` points of the world repository whose layer is being edited, its unsaved
    /// changes in; none when no repository's layer is.
    fn live_starts(&mut self) -> Vec<WorldStart> {
        let step = self.session.history();
        if let Some((at, starts)) = &self.areas.live {
            if *at == step {
                return starts.clone();
            }
        }
        let starts = self.read_live_starts();
        self.areas.live = Some((step, starts.clone()));
        starts
    }

    fn read_live_starts(&mut self) -> Vec<WorldStart> {
        let Some(pack) = self.session.mirror().map(|m| m.pack.clone()) else {
            return Vec::new();
        };
        let Some(mut repo) = self.rows.repo.clone() else {
            return Vec::new();
        };
        for p in repo.layers.iter_mut().flat_map(|l| l.packs.iter_mut()) {
            if p.dir == pack {
                let rels: Vec<String> = p.files.keys().cloned().collect();
                p.files = self.pack_texts(&pack, rels);
            }
        }
        lyceum_foundry::repo_world::world_starts(&repo)
    }

    /// The texts now of the files `rels` of the layer's pack in folder `pack`, and of those the
    /// tab has written, by their paths in the pack.
    fn pack_texts(&mut self, pack: &Path, rels: Vec<String>) -> BTreeMap<String, String> {
        let rels: BTreeSet<String> = rels
            .into_iter()
            .chain(self.areas.written.iter().cloned())
            .collect();
        rels.into_iter()
            .filter_map(|rel| {
                let text = self.session.rows_text(&pack.join(&rel))?;
                Some((rel, text))
            })
            .collect()
    }

    /// The files of the layer's pack in folder `pack` as the repository was read, by their paths
    /// in the pack.
    fn pack_files(&self, pack: &Path) -> Vec<String> {
        self.rows
            .repo
            .as_ref()
            .and_then(|r| {
                r.layers
                    .iter()
                    .flat_map(|l| &l.packs)
                    .find(|p| p.dir == pack)
            })
            .map(|p| p.files.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// The pack files `writes` (each its path in the pack and its text) written as the layer's
    /// rows, and `more`, in one step.
    fn write_pack(
        &mut self,
        pack: &Path,
        writes: Vec<(String, Option<String>)>,
        more: Vec<Op>,
    ) -> Result<(), String> {
        let mut ops: Vec<Op> = Vec::new();
        for (rel, text) in writes {
            ops.push(Op::WriteRows {
                file: pack.join(&rel),
                text,
            });
            self.areas.written.insert(rel);
        }
        ops.extend(more);
        let done = self.apply(&Op::Batch(ops), false).map(|_| ());
        self.areas.live = None;
        done
    }

    /// A spot more of starting area `area` where the camera stands, facing its way: a new area for
    /// a name no point has.
    ///
    /// # Errors
    /// A spot refused, no repository being edited, no class left, or a file that doesn't write.
    pub(super) fn start_add(&mut self, area: &str) -> Result<(), String> {
        let vocabulary = self
            .rows
            .vocabulary
            .clone()
            .ok_or_else(|| self.say("messages.not_in_repository"))?;
        let starts = self.live_starts();
        let camera = self
            .camera_spot()
            .ok_or_else(|| self.say("messages.off_world"))?;
        let (cell, at) = start_points::spot(&camera).map_err(|r| {
            self.say(match r {
                Refused::NoFloor => "areas.no_floor",
                Refused::OffLand => "areas.off_land",
                Refused::UnderGround => "areas.under_ground",
            })
        })?;
        let rotation = crate::camera::level_rotation(self.camera.yaw);
        let m = self
            .session
            .mirror()
            .ok_or_else(|| self.say("messages.not_in_repository"))?;
        let pack = m.pack.clone();
        let taken: BTreeSet<u32> = starts
            .iter()
            .filter_map(|s| u32::try_from(s.class).ok())
            .collect();
        let class = m
            .free_class(&taken)
            .ok_or_else(|| self.say("areas.no_class"))?;
        let name = start_points::point_name(&starts, area);
        let (poi, weenie) = start_points::point_rows(&name, class, cell, at, rotation);
        let session = &mut self.session;
        let writes = start_points::add(
            &vocabulary,
            &mut |rel| session.rows_text(&pack.join(rel)),
            &poi,
            &weenie,
        )?;
        self.write_pack(&pack, writes, Vec::new())
    }

    /// Spot `spot` taken away: the layer's own rows of it, or for a spot of a layer below, the
    /// patch's `[[remove]]` of its point. The world's last spot stays.
    ///
    /// # Errors
    /// The last spot, a spot below the base, no repository being edited, or a file that doesn't
    /// write.
    pub(super) fn start_remove(&mut self, spot: &WorldStart) -> Result<(), String> {
        let vocabulary = self
            .rows
            .vocabulary
            .clone()
            .ok_or_else(|| self.say("messages.not_in_repository"))?;
        let starts = self.live_starts();
        if starts.len() <= 1 {
            return Err(self.say("areas.last_spot"));
        }
        let m = self
            .session
            .mirror()
            .ok_or_else(|| self.say("messages.not_in_repository"))?;
        let (pack, patch) = (m.pack.clone(), m.patch);
        let weenie = start_points::weenie_item(&vocabulary, spot.class)?;
        // The weenie stays when the world below has it or another spot names it. One the mirror
        // views as SQL is taken away there, which takes its row away.
        let sql = m.file_of("weenie", &weenie);
        let shared = m.below_has(&weenie)
            || starts
                .iter()
                .any(|s| s.class == spot.class && s.point != spot.point);
        let viewed = !shared && self.session.rows_text(&sql).is_some();
        let below = self
            .rows
            .repo
            .as_ref()
            .is_some_and(|r| start_points::below(r, &pack, &spot.point));
        if below && !patch {
            return Err(self.say("messages.base_removes_nothing"));
        }
        let rels = self.pack_files(&pack);
        let files: Vec<(String, String)> = self.pack_texts(&pack, rels).into_iter().collect();
        let mut writes = start_points::remove(&vocabulary, &files, spot, shared || viewed)?;
        if below {
            let rel = lyceum_foundry::mirror::REMOVALS.to_owned();
            let text = self.session.rows_text(&pack.join(&rel));
            let item = start_points::poi_item(&vocabulary, &spot.point)?;
            let new = lyceum_foundry::layer_rows::write_removal(text.as_deref(), &item, true)?;
            writes.push((rel, new));
        }
        let more = if viewed {
            vec![Op::WriteSql {
                file: sql,
                text: None,
            }]
        } else {
            Vec::new()
        };
        self.write_pack(&pack, writes, more)
    }

    /// The tab's body in a world that starts its characters at its `Start:` points: each area
    /// with its spots.
    fn start_points_tab(&mut self, ui: &mut egui::Ui, starts: &[WorldStart]) {
        let t = self.text.table();
        let areas = start_points::areas(starts);
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        let mut add: Option<String> = None;
        let mut remove: Option<WorldStart> = None;
        ui.horizontal(|ui| {
            ui.label(t.get("areas.new"));
            ui.add(egui::TextEdit::singleline(&mut self.areas.new_name).desired_width(160.0));
            let name = self.areas.new_name.trim().to_owned();
            let taken = areas.iter().any(|a| same(&a.name, &name));
            if ui
                .add_enabled(
                    !name.is_empty() && !taken,
                    egui::Button::new(t.get("areas.add_here")),
                )
                .clicked()
            {
                add = Some(name);
            }
        });
        ui.separator();
        let last = starts.len() <= 1;
        egui::ScrollArea::vertical()
            .id_salt("start-points")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for a in &areas {
                    ui.strong(&a.name);
                    for s in &a.spots {
                        ui.horizontal(|ui| {
                            match (s.cell, s.at) {
                                (Some(cell), Some([x, y, z])) => {
                                    #[allow(clippy::cast_possible_truncation)] // meters, a turn
                                    let (at, turn) = (
                                        Vec3::new(x as f32, y as f32, z as f32),
                                        s.turn.map_or(Quat::IDENTITY, |[w, x, y, z]| {
                                            Quat::new(w as f32, x as f32, y as f32, z as f32)
                                        }),
                                    );
                                    let heading = starter_areas::heading(&turn);
                                    ui.monospace(format!(
                                        "0x{cell:08X}  {:.1}, {:.1}, {:.1}  {heading:.0}°",
                                        // Adding zero shows no height as 0.0, not -0.0.
                                        at.x + 0.0,
                                        at.y + 0.0,
                                        at.z + 0.0,
                                    ))
                                    .on_hover_text(&s.point);
                                    if ui.small_button(t.get("areas.go")).clicked() {
                                        let lb = u16::try_from(cell >> 16).unwrap_or(0);
                                        self.look_at(lb, at, 12.0, -heading, -20.0);
                                    }
                                }
                                _ => {
                                    ui.weak(&s.point);
                                }
                            }
                            if ui
                                .add_enabled(
                                    !last,
                                    egui::Button::new(t.get("areas.remove_place")).small(),
                                )
                                .clicked()
                            {
                                remove = Some(s.clone());
                            }
                        });
                    }
                    if ui.button(t.get("areas.add_place")).clicked() {
                        add = Some(a.name.clone());
                    }
                    ui.separator();
                }
            });
        let done = if let Some(name) = &add {
            let new = areas.iter().all(|a| !same(&a.name, name));
            self.start_add(name).map(|()| {
                if new {
                    self.areas.new_name.clear();
                }
            })
        } else if let Some(s) = &remove {
            self.start_remove(s)
        } else {
            Ok(())
        };
        if let Err(why) = done {
            self.panels.message = why;
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's starting areas)
    use super::*;

    fn start(point: &str) -> WorldStart {
        WorldStart {
            area: "Arwic".into(),
            point: point.into(),
            class: 2_300_001,
            cell: Some(0x6498_002C),
            at: Some([122.5, 76.5, 127.5]),
            turn: None,
        }
    }

    /// A world without `Start:` points, or one not edited as a repository's layer, shows the
    /// table's starter areas as before; a repository's world with them shows its points.
    #[test]
    fn a_world_without_start_points_shows_the_tables_starter_areas() {
        assert_eq!(screen(true, &[]), Screen::Table);
        assert_eq!(screen(false, &[start("Start: Arwic")]), Screen::Table);
        assert_eq!(screen(true, &[start("Start: Arwic")]), Screen::StartPoints);
    }
}
