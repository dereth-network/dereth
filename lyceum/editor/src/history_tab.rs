//! The History tab: the steps of the session's history in the order they were made, each with
//! what it was and where, the point the world stands at marked, the steps taken back after it in
//! gray. A click on a step takes the world to the point after it, undoing or doing again every
//! step between; the point it stands at can be given a name, a checkpoint, which the list shows.

use dereth_pack::session::Step;

use super::{EditorApp, UiAction};
use crate::docks::Tab;

/// What the History tab keeps between frames: the name being typed for the point it stands at.
#[derive(Debug, Default)]
pub struct HistoryView {
    pub name: String,
}

/// One row of the History tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The point the row takes the world to: the number of steps taken there.
    pub point: usize,
    /// The key of the step's words in the text's `[history]` table (`opened` for the start).
    pub label: String,
    pub detail: String,
    pub checkpoint: Option<String>,
    /// A step taken back, which a click does again.
    pub undone: bool,
    /// The point the world stands at.
    pub current: bool,
}

/// The rows of a history whose steps taken are `done`, oldest first, and taken back `undone`,
/// the next to be done again first: the start as the session opened it, then each step.
#[must_use]
pub fn rows(done: &[Step], undone: &[&Step]) -> Vec<Row> {
    let start = Row {
        point: 0,
        label: "opened".into(),
        detail: String::new(),
        checkpoint: None,
        undone: false,
        current: done.is_empty(),
    };
    let step = |i: usize, s: &Step, taken_back: bool| Row {
        point: i + 1,
        label: if s.label.is_empty() {
            "change".into()
        } else {
            s.label.clone()
        },
        detail: s.detail.clone(),
        checkpoint: s.checkpoint.clone(),
        undone: taken_back,
        current: !taken_back && i + 1 == done.len(),
    };
    std::iter::once(start)
        .chain(done.iter().enumerate().map(|(i, s)| step(i, s, false)))
        .chain(
            undone
                .iter()
                .enumerate()
                .map(|(i, s)| step(done.len() + i, s, true)),
        )
        .collect()
}

impl EditorApp {
    /// Show the History tab: where it is, else floating over the world view's right.
    pub fn open_history(&mut self) {
        self.bring_back(Tab::History);
        let world = self.world_rect.unwrap_or(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1400.0, 900.0),
        ));
        let size = egui::vec2(
            360.0_f32.min(world.width() - 32.0).max(240.0),
            480.0_f32.min(world.height() - 32.0).max(200.0),
        );
        let at = egui::Rect::from_min_size(
            egui::pos2(
                (world.max.x - size.x - 16.0).max(world.min.x),
                world.min.y + 16.0,
            ),
            size,
        );
        let dock = if self.dungeon.is_some() {
            self.dungeon_dock
                .get_or_insert_with(crate::docks::in_dungeon)
        } else {
            self.dock.get_or_insert_with(crate::docks::outdoors)
        };
        crate::docks::open_floating(dock, Tab::History, at);
        self.show_tab(Tab::History);
    }

    /// The History tab's body.
    pub(super) fn history_tab(&mut self, ui: &mut egui::Ui, out: &mut Vec<UiAction>) {
        let t = self.text.table();
        let (done, undone) = self.session.history_steps();
        let rows = rows(done, &undone);
        let at_start = done.is_empty();
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.history.name)
                    .hint_text(t.get("history.name_hint"))
                    .desired_width(180.0),
            );
            let named = ui
                .add_enabled(!at_start, egui::Button::new(t.get("history.name")))
                .on_hover_text(t.get("history.name_tip"));
            if named.clicked() {
                let name = std::mem::take(&mut self.history.name);
                out.push(UiAction::NameCheckpoint(Some(name)));
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("history")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for row in &rows {
                    let key = format!("history.{}", row.label);
                    let mut text = t.get(&key).to_owned();
                    if !row.detail.is_empty() {
                        text = format!("{text}  {}", row.detail);
                    }
                    let mut label = egui::RichText::new(text);
                    if row.undone {
                        label = label.weak();
                    }
                    ui.horizontal(|ui| {
                        if ui.selectable_label(row.current, label).clicked() && !row.current {
                            out.push(UiAction::JumpTo(row.point));
                        }
                        if let Some(name) = &row.checkpoint {
                            ui.label(egui::RichText::new(name).strong());
                            if row.current
                                && ui
                                    .small_button("×")
                                    .on_hover_text(t.get("history.unname_tip"))
                                    .clicked()
                            {
                                out.push(UiAction::NameCheckpoint(None));
                            }
                        }
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's history list)
    use super::*;

    fn step(label: &str, detail: &str, checkpoint: Option<&str>) -> Step {
        Step {
            label: label.into(),
            detail: detail.into(),
            checkpoint: checkpoint.map(str::to_owned),
            ..Step::default()
        }
    }

    /// The list starts at the session as it opened, then each step taken, the last one the point
    /// the world stands at, then the steps taken back; each takes the world to the point after it.
    /// A step that said nothing of itself is a change.
    #[test]
    fn the_list_runs_from_the_opened_world_through_the_steps_taken_back() {
        let done = [
            step("place_static", "A9B4", None),
            step("", "", Some("hills")),
        ];
        let back = step("terrain", "", None);
        let listed = rows(&done, &[&back]);
        let short: Vec<(usize, &str, Option<&str>, bool, bool)> = listed
            .iter()
            .map(|r| {
                (
                    r.point,
                    r.label.as_str(),
                    r.checkpoint.as_deref(),
                    r.undone,
                    r.current,
                )
            })
            .collect();
        assert_eq!(
            short,
            [
                (0, "opened", None, false, false),
                (1, "place_static", None, false, false),
                (2, "change", Some("hills"), false, true),
                (3, "terrain", None, true, false),
            ]
        );
        assert!(rows(&[], &[])[0].current, "nothing done: the start");
    }

    /// The editor has words for every step the history can list.
    #[test]
    fn every_kind_of_step_has_its_words() {
        let text = crate::text::Text::built_in();
        let table = text.table();
        for key in lyceum_foundry::edit::LABELS {
            let key = format!("history.{key}");
            assert_ne!(table.get(&key), key, "no words for {key}");
        }
    }
}
