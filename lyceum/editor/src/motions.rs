//! The motions of the weenie turning in the editor's head: beside it, the stance it stands in and
//! what it does there, each chosen from what its motion table has, and a Play button on each line
//! of its emotes that names a motion.
//!
//! The body plays them as one in the world does, by the client's own motion driver: into a stance
//! or a motion by the table's transition from the last, an action once and back to what it did
//! before. It stays where it is, as a body in a preview has nowhere to walk.

use dereth_animation::command::MotionCommand;
use dereth_animation::data::AnimAssets as _;
use dereth_animation::table::MotionTable;
use lyceum_foundry::content::{RowRef, SqlDoc};
use lyceum_foundry::edit::Weenie;
pub use lyceum_looks::motions::{choices, has, stances, Ask, Choices, Stands};

use super::EditorApp;

/// The motions emote action `a` of `set` has its weenie do, after the stance and the motion the
/// set is for; none for an action that names no motion.
#[must_use]
pub fn of_action(doc: &SqlDoc, set: RowRef, a: RowRef) -> Vec<MotionCommand> {
    let motion = |row, c| {
        let v = doc.cell(row, c)?;
        let n = lyceum_foundry::sql_ids::number(&v)?;
        Some(MotionCommand(n)).filter(|m| *m != MotionCommand::NONE && *m != MotionCommand::INVALID)
    };
    let Some(does) = motion(a, "motion") else {
        return Vec::new();
    };
    let first = [motion(set, "style"), motion(set, "substyle")];
    first.into_iter().flatten().chain([does]).collect()
}

impl EditorApp {
    /// A motion as the editor calls it: by the server's name, else the client's.
    fn motion_words(&self, c: MotionCommand) -> String {
        let of = if c.is_style() {
            "MotionStance"
        } else {
            "MotionCommand"
        };
        self.enum_words(of, c.0)
            .or_else(|| c.name().map(super::fields::spaced))
            .unwrap_or_else(|| format!("0x{:08X}", c.0))
    }

    /// Row `c` of the open list, drawn at `r`, when it is scrolled into view.
    fn drew_motion(&mut self, ui: &egui::Ui, c: MotionCommand, r: egui::Rect) {
        if ui.clip_rect().contains_rect(r) {
            self.appearance.motion_rows.push((c, r));
        }
    }

    /// The motion table of the body in the editor's head.
    pub(super) fn motions_drawn(&self) -> Option<MotionTable> {
        let id = self.appearance.preview.drawn()?.motions?;
        self.core.anim_assets.motion_table(id).map(MotionTable::new)
    }

    /// Beside the weenie in the editor's head: the stance it stands in and what it does there,
    /// each to choose, and Rest. Nothing for one with no motions.
    pub(super) fn motion_choices(&mut self, ui: &mut egui::Ui, w: &Weenie) {
        let (Some(now), Some(table)) = (self.appearance.preview.stands, self.motions_drawn())
        else {
            return;
        };
        let t = self.text.table();
        let mut ask = None;
        ui.horizontal(|ui| {
            let r = egui::ComboBox::from_id_salt(("stance", w.clone()))
                .selected_text(self.motion_words(now.stance))
                .height(320.0)
                .show_ui(ui, |ui| {
                    for s in stances(&table) {
                        let r = ui.selectable_label(s == now.stance, self.motion_words(s));
                        self.drew_motion(ui, s, r.rect);
                        if r.clicked() {
                            ask = Some(Ask::Do(vec![s]));
                        }
                    }
                });
            let r = r.response.on_hover_text(t.get("motions.stance"));
            self.appearance.stance_button = Some(r.rect);
            let doing = now.action.unwrap_or(now.motion);
            let r = egui::ComboBox::from_id_salt(("motion", w.clone()))
                .selected_text(self.motion_words(doing))
                .height(320.0)
                .show_ui(ui, |ui| {
                    let c = choices(&table, now);
                    let lasting = c.lasting.len();
                    let named = |list: Vec<MotionCommand>| {
                        let named = list.into_iter().map(|m| (self.motion_words(m), m));
                        let mut named: Vec<_> = named.collect();
                        named.sort_unstable();
                        named
                    };
                    let rows = [named(c.lasting), named(c.once)].concat();
                    for (n, (words, m)) in rows.into_iter().enumerate() {
                        if n == lasting {
                            ui.separator();
                        }
                        let r = ui.selectable_label(m == doing, words);
                        self.drew_motion(ui, m, r.rect);
                        if r.clicked() {
                            ask = Some(Ask::Do(vec![m]));
                        }
                    }
                });
            let r = r.response.on_hover_text(t.get("motions.motion"));
            self.appearance.motion_button = Some(r.rect);
            let r = ui.small_button(t.get("motions.rest"));
            self.appearance.rest_button = Some(r.rect);
            if r.clicked() {
                ask = Some(Ask::Rest);
            }
        });
        if self.appearance.preview.refused {
            ui.weak(t.get("motions.no_way"));
        }
        if ask.is_some() {
            self.appearance.preview.ask = ask;
        }
    }

    /// On an emote action that names a motion: a button that has the weenie in the editor's head
    /// do it, from the stance and the motion its set is for.
    pub(super) fn play_action(&mut self, ui: &mut egui::Ui, key: &str, does: Vec<MotionCommand>) {
        let (Some(last), Some(table)) = (does.last(), self.motions_drawn()) else {
            return;
        };
        let t = self.text.table();
        let known = has(&table, *last);
        let r = ui
            .add_enabled(known, egui::Button::new(t.get("motions.play")).small())
            .on_disabled_hover_text(t.get("motions.none"));
        self.editor
            .row_buttons
            .push((format!("{key}:play"), r.rect));
        if r.clicked() {
            self.appearance.preview.ask = Some(Ask::Do(does));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIT: MotionCommand = MotionCommand::SITTING;
    const BOW: MotionCommand = MotionCommand::BOW_DEEP;
    const WAVE: MotionCommand = MotionCommand::WAVE;
    const CALM: MotionCommand = MotionCommand::NON_COMBAT;

    #[test]
    fn an_actions_motion_comes_after_the_stance_and_the_motion_its_set_is_for() {
        let sql = format!(
            "INSERT INTO `weenie_properties_emote` (`object_Id`, `category`, `probability`, `style`, `substyle`)
VALUES (1, 5, 1, {} /* NonCombat */, {});
SET @parent_id = LAST_INSERT_ID();
INSERT INTO `weenie_properties_emote_action` (`emote_Id`, `order`, `type`, `motion`)
VALUES (@parent_id, 0, 5, {} /* BowDeep */), (@parent_id, 1, 10, NULL);
INSERT INTO `weenie_properties_emote` (`object_Id`, `category`, `probability`, `style`, `substyle`)
VALUES (1, 7, 1, NULL, NULL);
SET @parent_id = LAST_INSERT_ID();
INSERT INTO `weenie_properties_emote_action` (`emote_Id`, `order`, `type`, `motion`)
VALUES (@parent_id, 0, 5, {});
",
            CALM.0, SIT.0, BOW.0, WAVE.0
        );
        let doc = SqlDoc::parse(&sql);
        let of = |set: usize, n: usize| {
            let s = &doc.emote_sets()[set];
            of_action(&doc, s.emote, doc.actions(s)[n])
        };
        assert_eq!(of(0, 0), [CALM, SIT, BOW]);
        assert_eq!(of(0, 1), []);
        assert_eq!(of(1, 0), [WAVE]);
    }
}
