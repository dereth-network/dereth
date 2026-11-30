//! The Quests window: the world's quests, each with the letter of where it came from, its name in
//! the install, whether its player is shown it, and whether the world changed it. The one chosen
//! shows every field, and each of its steps with every field, changed as the inspector's are, with
//! Put back for a row the world changed.

use athenaeum_foundry::fields;
use athenaeum_foundry::Layer;
use yalain_content::Words;
use yalain_world_db::merge::item_key;
use yalain_world_db::rows::{Located, Row};

use super::fields::{control, Typing};
use super::{badge, plain_name, Editor};

/// How tall a line of the list is, points.
const LINE: f32 = 18.0;

/// What the Quests window holds between frames.
#[derive(Debug, Clone, Default)]
pub struct Quests {
    pub open: bool,
    /// The item of the quest chosen.
    pub chosen: Option<String>,
    /// What the list is narrowed to: words of a quest's name, or its id.
    pub find: String,
    /// The chosen quest's fields, then each of its steps', as typed: each row's item and its
    /// fields' text; and the item and revision they are of.
    fields: Vec<(String, Vec<(String, String)>)>,
    fields_of: Option<(String, u64)>,
    /// The world's quests as listed, and the revision they are of.
    list: Vec<Listed>,
    list_of: Option<u64>,
}

/// A quest of the list: its item and id, its name in the install, whether its player is not
/// shown it, the letter of where it came from (and that in words), and whether the world changed
/// it or added it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub item: String,
    pub id: u32,
    pub name: String,
    pub hidden: bool,
    pub letter: &'static str,
    pub from: String,
    pub mark: &'static str,
}

impl Editor<'_> {
    /// The Quests window's rows, the chosen quest's first and then its steps', each with its
    /// fields, as the last frame drew them.
    #[must_use]
    pub fn quest_fields(&self) -> &[(String, Vec<(String, String)>)] {
        &self.quests.fields
    }

    /// A quest's name in the install (empty where it has none), and whether its definition has a
    /// description to show its player.
    fn quest_install(&mut self, id: u32, state: Option<u32>) -> (String, bool) {
        let install = self.install;
        self.quest_names
            .entry((id, state))
            .or_insert_with(|| match install.quest_definition(state, id) {
                None => (String::new(), false),
                Some(def) => {
                    let name = match &def.name {
                        Words::Ref(string, table) => install
                            .string(*string, *table)
                            .map(|n| plain_name(&n))
                            .unwrap_or_default(),
                        Words::Literal(n) => plain_name(n),
                    };
                    (name, def.description.0 != 0)
                }
            })
            .clone()
    }

    /// The world's quests, by id, each with its name and whether it is hidden from its player.
    pub fn quest_list(&mut self) -> &[Listed] {
        if self.quests.list_of != Some(self.session.revision()) {
            let mut quests: Vec<(u32, Option<u32>, Option<bool>, Located)> = self
                .session
                .quests()
                .iter()
                .filter_map(|l| match &l.row {
                    Row::Quest(q) => Some((q.id, q.state, q.visible, l.clone())),
                    _ => None,
                })
                .collect();
            quests.sort_by_key(|q| q.0);
            let mut list = Vec::with_capacity(quests.len());
            for (id, state, visible, l) in quests {
                let Some(item) = item_key(&l) else { continue };
                let (name, described) = self.quest_install(id, state);
                let (letter, from) = badge(l.row.prov());
                let mark = match self.session.quest_layer(&l) {
                    Layer::Base => "",
                    Layer::Target if self.session.quest_was(&item).is_some() => " (changed)",
                    Layer::Target => " (new)",
                    Layer::Other => " (another pack's)",
                };
                list.push(Listed {
                    item,
                    id,
                    name,
                    hidden: !visible.unwrap_or(described),
                    letter,
                    from,
                    mark,
                });
            }
            self.quests.list = list;
            self.quests.list_of = Some(self.session.revision());
        }
        &self.quests.list
    }

    /// A row of the Quests window, by its item.
    fn quest_row(&self, item: &str) -> Option<Located> {
        self.session
            .quests()
            .iter()
            .find(|l| item_key(l).as_deref() == Some(item))
            .cloned()
    }

    pub(super) fn quests_window(&mut self, ctx: &egui::Context) {
        if !self.quests.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Quests")
            .open(&mut open)
            .default_size([460.0, 620.0])
            .show(ctx, |ui| {
                self.quests_list(ui);
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("quest fields")
                    .show(ui, |ui| self.chosen_quest(ui));
            });
        self.quests.open = open;
    }

    /// The world's quests, narrowed to what is typed, each to choose.
    fn quests_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Find");
            ui.add(
                egui::TextEdit::singleline(&mut self.quests.find)
                    .hint_text("name or id")
                    .desired_width(200.0),
            );
        });
        let find = self.quests.find.trim().to_lowercase();
        self.quest_list();
        let all = std::mem::take(&mut self.quests.list);
        let found: Vec<&Listed> = all
            .iter()
            .filter(|q| {
                find.is_empty()
                    || q.name.to_lowercase().contains(&find)
                    || format!("{:#010x}", q.id).contains(&find)
            })
            .collect();
        let mut chose = None;
        egui::ScrollArea::vertical()
            .id_salt("quests")
            .max_height(240.0)
            .show_rows(ui, LINE, found.len(), |ui, shown| {
                for q in &found[shown] {
                    let hidden = if q.hidden { "  hidden" } else { "" };
                    let chosen = self.quests.chosen.as_deref() == Some(q.item.as_str());
                    if ui
                        .selectable_label(
                            chosen,
                            format!(
                                "[{}] {:#010X}  {}{hidden}{}",
                                q.letter, q.id, q.name, q.mark
                            ),
                        )
                        .on_hover_text(&q.from)
                        .clicked()
                    {
                        chose = Some(q.item.clone());
                    }
                }
            });
        ui.label(egui::RichText::new(format!("{} quests", found.len())).weak());
        drop(found);
        self.quests.list = all;
        if let Some(item) = chose {
            self.quests.chosen = Some(item);
        }
    }

    /// The chosen quest: its fields, and each of its steps with its fields.
    fn chosen_quest(&mut self, ui: &mut egui::Ui) {
        let Some(item) = self.quests.chosen.clone() else {
            ui.label("Choose a quest above.");
            return;
        };
        let Some(quest) = self.quest_row(&item) else {
            ui.label(format!("{item} is not in the world any more."));
            return;
        };
        let Row::Quest(q) = &quest.row else {
            return;
        };
        let mut steps: Vec<Located> = self
            .session
            .quests()
            .iter()
            .filter(|l| matches!(&l.row, Row::Step(s) if s.quest == q.id))
            .cloned()
            .collect();
        steps.sort_by_key(|l| match &l.row {
            Row::Step(s) => (s.needs, s.key.clone()),
            _ => (0, String::new()),
        });
        let rows: Vec<(String, Located)> = std::iter::once(quest.clone())
            .chain(steps)
            .filter_map(|l| Some((item_key(&l)?, l)))
            .collect();
        let fresh =
            self.quests.fields_of.as_ref() != Some(&(item.clone(), self.session.revision()));
        if fresh {
            self.quests.fields = rows
                .iter()
                .map(|(item, l)| {
                    let texts = fields::of(&l.row)
                        .iter()
                        .map(|f| (f.name.to_string(), fields::text(&l.row, f.name)))
                        .collect();
                    (item.clone(), texts)
                })
                .collect();
            self.quests.fields_of = Some((item.clone(), self.session.revision()));
        }
        let (name, _) = self.quest_install(q.id, q.state);
        ui.strong(if name.is_empty() { &item } else { &name });
        ui.label(egui::RichText::new(&item).weak());
        let mut texts = std::mem::take(&mut self.quests.fields);
        let mut set = None;
        let mut wrong = None;
        let mut put_back = None;
        for (i, ((row_item, l), (_, row_texts))) in rows.iter().zip(texts.iter_mut()).enumerate() {
            let mut body = |ui: &mut egui::Ui| {
                let (letter, words) = badge(l.row.prov());
                ui.label(format!("[{letter}] {words}"));
                let layer = self.session.quest_layer(l);
                match layer {
                    Layer::Base => ui.label(
                        egui::RichText::new(format!(
                            "The database's row (pack {}). A change writes this world's own row.",
                            l.pack
                        ))
                        .weak(),
                    ),
                    Layer::Other => ui.label(
                        egui::RichText::new(format!(
                            "Pack {}'s row: this session edits {}.",
                            l.pack,
                            self.session.target()
                        ))
                        .weak(),
                    ),
                    Layer::Target => {
                        ui.label(egui::RichText::new(format!("{}:{}", l.file, l.line)).weak())
                    }
                };
                let mut group = "";
                let mut typing = Typing::default();
                egui::Grid::new(("quest fields", row_item))
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        for (f, (_, text)) in fields::of(&l.row).iter().zip(row_texts.iter_mut()) {
                            if f.group != group {
                                group = f.group;
                                ui.label(egui::RichText::new(group).strong());
                                ui.end_row();
                            }
                            ui.label(f.name).on_hover_text(f.hint);
                            ui.push_id((row_item, f.name), |ui| {
                                match control(ui, f, text, &l.row, &mut typing) {
                                    Ok(Some(v)) => set = Some((i, f.name, v)),
                                    Ok(None) => {}
                                    Err(why) => wrong = Some(why),
                                }
                            });
                            ui.end_row();
                        }
                    });
                if layer == Layer::Target
                    && self.session.quest_was(row_item).is_some()
                    && ui
                        .button("Put back")
                        .on_hover_text("as the database has it")
                        .clicked()
                {
                    put_back = Some(row_item.clone());
                }
            };
            match &l.row {
                Row::Step(s) => {
                    egui::CollapsingHeader::new(format!("Step {}", s.key))
                        .id_salt(("step", row_item))
                        .default_open(true)
                        .show(ui, body);
                }
                _ => {
                    body(ui);
                    ui.separator();
                    ui.strong(match rows.len() - 1 {
                        0 => "No steps".to_string(),
                        1 => "1 step".to_string(),
                        n => format!("{n} steps"),
                    });
                }
            }
        }
        self.quests.fields = texts;
        if let Some(why) = wrong {
            self.status = why;
            self.quests.fields_of = None;
        }
        if let Some((i, field, value)) = set {
            let (row_item, l) = &rows[i];
            if fields::text(&l.row, field) != value.trim() {
                match self
                    .session
                    .set(row_item, field, &fields::toml(&l.row, field, &value))
                {
                    Ok(_) => self.status = format!("{row_item}: {field} set"),
                    Err(err) => {
                        self.status = err;
                        self.quests.fields_of = None;
                    }
                }
            }
        }
        if let Some(row_item) = put_back {
            match self.session.put_back(&row_item) {
                Ok(()) => self.status = format!("put {row_item} back"),
                Err(err) => self.status = err,
            }
        }
    }
}
