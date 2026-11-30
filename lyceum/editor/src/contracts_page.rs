//! The Tables tab's Contracts page: every contract the world's packs write, by number, each with
//! the pack that writes it and what the checks warn of ([`lyceum_foundry::contract_views`]). A
//! click opens one: the pack being edited's own is edited field by field, each field written into
//! its row when it is left; another pack's is shown as it is, and may be duplicated into this one.
//! Quest flags are chosen from the world's quests. New and Duplicate number the contract past the
//! pack's highest; Delete takes its row out. Each change is one step of the history.

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::tables::ContractTable;
use dereth_assets::Decode;
use dereth_primitives::DataId;
use lyceum_foundry::content_check::quest_key;
use lyceum_foundry::contract_views::{self as views, PackContract};
use lyceum_foundry::edit::Op;
use lyceum_foundry::quests::Whose;
use lyceum_foundry::tables::CONTRACTS;
use toml::Value as T;

use super::EditorApp;

/// How many quests a flag's list shows at once; its search narrows the rest.
const QUESTS_SHOWN: usize = 200;

/// A change the page asks for.
enum Change {
    /// Fields of the contract at the file and number given, set or (`None`) taken away.
    Set(std::path::PathBuf, u32, Vec<(&'static str, Option<T>)>),
    /// A new contract, with the fields given (none: a new one, named).
    New(Vec<(String, T)>),
    /// The contract's row taken out.
    Delete(std::path::PathBuf, u32),
}

impl EditorApp {
    /// The contracts the files have below the packs, each with its name.
    fn files_contracts(&self) -> BTreeMap<u32, String> {
        self.session
            .base()
            .read_portal(DataId(CONTRACTS))
            .and_then(|b| ContractTable::decode_payload(DataId(CONTRACTS), &b).ok())
            .map(|t| {
                t.contracts
                    .into_iter()
                    .map(|(id, c)| (id, c.strings[0].clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The world's registered quests by name, and whether that is all of them: the server's
    /// database is known, or the world is a repository whose rows are its own.
    fn registered_quests(&mut self) -> (Vec<String>, bool) {
        let known = self.session.mirror().is_some() || !self.session.server_quests().is_empty();
        let mut names: Vec<String> = self
            .world_quests()
            .iter()
            .filter(|q| q.whose != Whose::Nobody)
            .map(|q| q.name.clone())
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        (names, known)
    }

    /// The Contracts page.
    pub(super) fn contracts_page(&mut self, ui: &mut egui::Ui, t: &crate::text::Table, pack: &str) {
        let all = views::contracts(self.session.packs());
        let files = self.files_contracts();
        let (quests, known) = self.registered_quests();
        let keys: BTreeSet<String> = quests.iter().map(|q| quest_key(q)).collect();
        let findings = views::findings(&all, &files, known.then_some(&keys));
        let target = self.session.target();
        let mut change: Option<Change> = None;
        let open = self
            .tables
            .contract
            .and_then(|(p, id)| all.iter().find(|c| c.pack == p && c.id() == id).cloned());
        match open {
            Some(c) => {
                let found: Vec<&str> = findings
                    .iter()
                    .filter(|f| f.pack == c.pack && f.at == c.at)
                    .map(|f| f.text.as_str())
                    .collect();
                self.contract_card(ui, t, &c, &found, &quests, &mut change);
            }
            None => {
                self.tables.contract = None;
                ui.horizontal(|ui| {
                    if ui.button(t.get("tables.new_contract")).clicked() {
                        change = Some(Change::New(Vec::new()));
                    }
                    ui.weak(t.fill("tables.contracts_of", &[("pack", &pack)]));
                });
                ui.separator();
                if all.is_empty() {
                    ui.label(t.get("tables.no_contracts"));
                }
                let shown: Vec<&PackContract> = all
                    .iter()
                    .filter(|c| {
                        self.shown(&format!(
                            "{} {} {}",
                            c.id(),
                            c.text("name").unwrap_or_default(),
                            c.pack_name
                        ))
                    })
                    .collect();
                egui::ScrollArea::vertical()
                    .id_salt("tables-contracts")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Grid::new("tables-contracts-grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for c in shown {
                                    ui.label(c.id().to_string());
                                    let name = c.text("name").unwrap_or_default();
                                    if ui.selectable_label(false, name).clicked() {
                                        self.tables.contract = Some((c.pack, c.id()));
                                    }
                                    ui.weak(&c.pack_name);
                                    let n = findings
                                        .iter()
                                        .filter(|f| f.pack == c.pack && f.at == c.at)
                                        .count();
                                    if n > 0 {
                                        ui.colored_label(
                                            super::panels::mark::WARN,
                                            t.fill("tables.warnings", &[("n", &n)]),
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            }
        }
        if let Some(c) = change {
            if let Err(why) = self.contract_change(c, &all, &files, target) {
                self.panels.message = why;
            }
        }
    }

    /// The contract opened: its fields, editable when the pack being edited writes it.
    fn contract_card(
        &mut self,
        ui: &mut egui::Ui,
        t: &crate::text::Table,
        c: &PackContract,
        found: &[&str],
        quests: &[String],
        change: &mut Option<Change>,
    ) {
        let mine = c.pack == self.session.target();
        let id = c.id();
        if ui.link(t.get("tables.back")).clicked() {
            self.tables.contract = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(t.fill("tables.contract", &[("id", &id)]));
            let dir = &self.session.packs()[c.pack].dir;
            ui.weak(t.fill(
                "tables.written_by",
                &[
                    ("pack", &c.pack_name),
                    ("file", &super::quests_tab::shown_path(&c.at.file, dir)),
                ],
            ));
            if ui
                .button(t.get("tables.duplicate"))
                .on_hover_text(t.get("tables.duplicate_tip"))
                .clicked()
            {
                let text = self.session.rows_text(&c.at.file);
                *change = Some(Change::New(views::copied(text.as_deref(), id)));
            }
            if mine && ui.button(t.get("tables.delete")).clicked() {
                *change = Some(Change::Delete(c.at.file.clone(), id));
            }
        });
        if !mine {
            ui.weak(t.get("tables.other_pack"));
        }
        for f in found {
            ui.colored_label(super::panels::mark::WARN, *f);
        }
        ui.separator();
        let file = c.at.file.clone();
        let mut set = |fields: Vec<(&'static str, Option<T>)>| {
            *change = Some(Change::Set(file.clone(), id, fields));
        };
        egui::ScrollArea::vertical()
            .id_salt("tables-contract")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("tables-contract-grid")
                    .num_columns(2)
                    .show(ui, |ui| {
                        for field in views::WORDS {
                            ui.label(t.get(&format!("tables.contract_{field}")));
                            let now = c.text(field).unwrap_or_default();
                            let key = format!("contract {id} {field}");
                            if !mine {
                                ui.label(now);
                            } else if field == "description" {
                                if let Some(v) = self.paragraph(ui, &key, now, 380.0) {
                                    set(vec![(field, views::typed(&v))]);
                                }
                            } else if let Some(v) = self.words(ui, &key, now, 380.0) {
                                set(vec![(field, views::typed(&v))]);
                            }
                            ui.end_row();
                        }
                        ui.strong(t.get("tables.quest_flags"));
                        ui.end_row();
                        for field in views::FLAGS {
                            ui.label(t.get(&format!("tables.contract_{field}")))
                                .on_hover_text(t.get(&format!("tables.contract_{field}_tip")));
                            let now = c.text(field).unwrap_or_default();
                            if !mine {
                                ui.label(now);
                            } else if let Some(v) = self.flag_pick(ui, t, id, field, now, quests) {
                                set(vec![(field, views::typed(&v))]);
                            }
                            ui.end_row();
                        }
                        ui.strong(t.get("tables.places"));
                        ui.end_row();
                        for field in views::PLACES {
                            ui.label(t.get(&format!("tables.contract_{field}")));
                            ui.horizontal(|ui| {
                                ui.label(c.place(field).map_or_else(
                                    || t.get("tables.none").to_owned(),
                                    views::place_words,
                                ));
                                if !mine {
                                    return;
                                }
                                if ui
                                    .small_button(t.get("tables.here"))
                                    .on_hover_text(t.get("tables.here_tip"))
                                    .clicked()
                                {
                                    match self.place_here() {
                                        Ok(p) => set(vec![(field, Some(p))]),
                                        Err(why) => self.panels.message = why,
                                    }
                                }
                                if c.place(field).is_some()
                                    && ui.small_button(t.get("tables.clear")).clicked()
                                {
                                    set(vec![(field, None)]);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
    }

    /// A quest flag: chosen from the world's quests, searched by name, or none; a name no quest
    /// registers may be used as typed. The name chosen (empty for none), once chosen.
    fn flag_pick(
        &mut self,
        ui: &mut egui::Ui,
        t: &crate::text::Table,
        id: u32,
        field: &str,
        now: &str,
        quests: &[String],
    ) -> Option<String> {
        let mut chosen = None;
        let shown = if now.is_empty() {
            t.get("tables.none")
        } else {
            now
        };
        egui::ComboBox::from_id_salt(("contract-flag", id, field))
            .selected_text(shown)
            .width(260.0)
            .height(320.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.tables.flag_find)
                        .hint_text(t.get("tables.find_quest")),
                );
                let find = self.tables.flag_find.trim().to_owned();
                if ui
                    .selectable_label(now.is_empty(), t.get("tables.none"))
                    .clicked()
                {
                    chosen = Some(String::new());
                }
                let want = find.to_lowercase();
                for q in quests
                    .iter()
                    .filter(|q| want.is_empty() || q.to_lowercase().contains(&want))
                    .take(QUESTS_SHOWN)
                {
                    if ui.selectable_label(q == now, q).clicked() {
                        chosen = Some(q.clone());
                    }
                }
                let registered = quests.iter().any(|q| quest_key(q) == quest_key(&find));
                if !find.is_empty()
                    && !registered
                    && ui
                        .button(t.fill("tables.use_typed", &[("name", &find)]))
                        .clicked()
                {
                    chosen = Some(find.clone());
                }
                if chosen.is_some() {
                    ui.close();
                }
            });
        if chosen.is_some() {
            self.tables.flag_find.clear();
        }
        chosen.filter(|c| c != now)
    }

    /// A paragraph of words: its text now, typed and given back once left (and changed).
    fn paragraph(&mut self, ui: &mut egui::Ui, id: &str, now: &str, width: f32) -> Option<String> {
        let typing = self
            .tables
            .typing
            .as_ref()
            .filter(|(f, _)| f == id)
            .map(|(_, s)| s.clone());
        let mut s = typing.clone().unwrap_or_else(|| now.to_owned());
        let r = ui.add(
            egui::TextEdit::multiline(&mut s)
                .desired_width(width)
                .desired_rows(super::form::LINES),
        );
        if r.changed() {
            self.tables.typing = Some((id.to_owned(), s.clone()));
        }
        if r.lost_focus() && typing.is_some() {
            self.tables.typing = None;
            return (s.trim() != now).then(|| s.trim().to_owned());
        }
        None
    }

    /// Make the change the page asked for in the pack being edited, as one step of the history;
    /// a new contract is opened.
    fn contract_change(
        &mut self,
        change: Change,
        all: &[PackContract],
        files: &BTreeMap<u32, String>,
        target: usize,
    ) -> Result<(), String> {
        let (file, text, open) = match change {
            Change::Set(file, id, fields) => {
                let text = self.session.rows_text(&file);
                let new = views::set(text.as_deref(), id, &fields)?;
                (file, new, Some(id))
            }
            Change::New(mut fields) => {
                let ids: BTreeSet<u32> = files.keys().copied().collect();
                let id = views::free_id(all, target, &ids);
                if !fields.iter().any(|(k, _)| k == "name") {
                    fields.insert(
                        0,
                        ("name".into(), T::String(self.say("tables.new_contract"))),
                    );
                }
                let file = self.records_file(views::FILE);
                let text = self.session.rows_text(&file);
                let set: Vec<(&str, Option<T>)> = fields
                    .iter()
                    .map(|(k, v)| (k.as_str(), Some(v.clone())))
                    .collect();
                let new = views::set(text.as_deref(), id, &set)?;
                (file, new, Some(id))
            }
            Change::Delete(file, id) => {
                let text = self.session.rows_text(&file);
                let new = views::removed(text.as_deref(), id)?;
                (file, new, None)
            }
        };
        if text != self.session.rows_text(&file) {
            self.apply(&Op::WriteTables { file, text }, false)?;
        }
        self.tables.contract = open.map(|id| (target, id));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's Contracts page)
    use super::*;

    /// Every label the page shows has words in the text: each field's, each flag's hint, and the
    /// page's own.
    #[test]
    fn every_word_the_contracts_page_shows_is_in_the_text() {
        let t = crate::text::read(crate::text::BUILT_IN).unwrap();
        let fields = views::WORDS
            .iter()
            .chain(views::FLAGS.iter())
            .chain(views::PLACES.iter())
            .map(|f| format!("tables.contract_{f}"));
        let tips = views::FLAGS
            .iter()
            .map(|f| format!("tables.contract_{f}_tip"));
        let page = [
            "contracts",
            "new_contract",
            "contracts_of",
            "no_contracts",
            "warnings",
            "back",
            "contract",
            "written_by",
            "duplicate",
            "duplicate_tip",
            "delete",
            "other_pack",
            "quest_flags",
            "places",
            "none",
            "here",
            "here_tip",
            "clear",
            "find_quest",
            "use_typed",
        ]
        .map(|k| format!("tables.{k}"));
        for k in fields.chain(tips).chain(page) {
            assert!(t.contains_key(&k), "{k}");
        }
    }
}
