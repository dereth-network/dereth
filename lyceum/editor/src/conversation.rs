//! A talk with the weenie being edited, tried on the editor's own world: what the player does,
//! and the level, quests and items they come with, are chosen over its emotes, and its server says
//! what the weenie answers. The server keeps nothing of it. Once it was asked, whatever is chosen
//! is tried at once.

use std::collections::BTreeMap;
use std::rc::Rc;

use dereth_client_contract::chat::failure::handle_failure_event;
use dereth_progression::conversation::{Answered, Deed, Done, Ended, Heard, How, Why};
use dereth_progression::order::Item;
use lyceum_foundry::content::{RowRef, SqlDoc};
use lyceum_foundry::edit::Weenie;
use lyceum_foundry::sql_ids::number;
use lyceum_play::{Talk, Who};

use super::emotes::action_kind;
use super::form::quests_named;
use super::{EditorApp, UiAction};
use crate::text::Table;

/// So many weenies are offered for what is typed.
const OFFERED: usize = 8;

/// How long ago a quest was done, in seconds, and the text of each.
const AGO: [(u32, &str); 6] = [
    (0, "talk.just_now"),
    (3600, "talk.hour"),
    (24 * 3600, "talk.day"),
    (7 * 24 * 3600, "talk.week"),
    (31 * 24 * 3600, "talk.month"),
    (366 * 24 * 3600, "talk.year"),
];

/// A talk asked of the server.
#[derive(Debug, Clone)]
struct Asked {
    of: Weenie,
    talk: Talk,
    /// The weenie as it was asked: the lines that ran are those it has while it is the same.
    doc: Option<Rc<SqlDoc>>,
    /// Where the server's log stood.
    mark: usize,
}

/// The talk chosen, and the last answer.
#[derive(Debug, Default)]
pub struct Trying {
    of: Option<Weenie>,
    pub does: Vec<Deed>,
    pub level: u32,
    pub quests: BTreeMap<String, Done>,
    pub carries: Vec<Item>,
    luck: u32,
    /// What is typed: words to say, a thing to give, a quest, a thing to carry.
    typed: [String; 4],
    asked: Option<Asked>,
    waiting: bool,
    pub answer: Option<Result<Answered, String>>,
    /// Each button by what it does, as drawn last.
    pub buttons: Vec<(String, egui::Rect)>,
}

/// The things a script names, by class: those its sets answer to and those its actions name, but
/// for what it only hands out.
fn things_named(doc: &SqlDoc) -> Vec<u32> {
    let mut out = Vec::new();
    let mut add = |r: RowRef| {
        let class = doc.cell(r, "weenie_Class_Id").and_then(|v| number(&v));
        if let Some(c) = class.filter(|c| *c > 0 && !out.contains(c)) {
            out.push(c);
        }
    };
    for set in doc.emote_sets() {
        add(set.emote);
        for a in doc.actions(&set) {
            let kind = doc.cell(a, "type").and_then(|v| number(&v));
            let kind = kind.and_then(action_kind);
            if kind.is_none_or(|k| k.key != "give") {
                add(a);
            }
        }
    }
    out
}

fn why_words(t: &Table, why: Why) -> String {
    let key = match why {
        Why::Gone => "talk.gone",
        Why::NotAsked => "talk.not_asked",
        Why::NotHad => "talk.not_had",
        Why::NotAlive => "talk.not_alive",
    };
    t.get(key).to_owned()
}

/// What the player reads or hears.
fn heard_words(t: &Table, heard: &Heard) -> String {
    let Heard { how, who, text } = heard;
    let text = text.trim_end();
    let key = match how {
        How::Says => "talk.says",
        How::Tells => "talk.tells",
        How::Asks => "talk.asks",
        How::Shows => "talk.shows",
        How::Acts | How::Writes => return text.to_owned(),
        How::Refuses => {
            let (code, with) = text.split_once(' ').unwrap_or((text, ""));
            let said = code.parse().ok();
            let said = said.and_then(|c| handle_failure_event(c, with));
            return said.map_or_else(
                || t.fill("talk.refuses", &[("code", &code)]),
                |m| m.body.trim_end().to_owned(),
            );
        }
    };
    t.fill(key, &[("who", who), ("text", &text)])
}

impl Trying {
    fn about(&mut self, w: &Weenie) {
        if self.of.as_ref() != Some(w) {
            *self = Self {
                of: Some(w.clone()),
                does: vec![Deed::Uses],
                level: 50,
                ..Self::default()
            };
        }
    }

    /// Whether the talk is one with `w`, whose emotes have been drawn.
    #[must_use]
    pub fn is_with(&self, w: &Weenie) -> bool {
        self.of.as_ref() == Some(w)
    }

    /// Where button `what` was drawn last.
    #[must_use]
    pub fn button(&self, what: &str) -> Option<egui::Rect> {
        let found = self.buttons.iter().find(|(b, _)| b == what);
        found.map(|(_, r)| *r)
    }

    fn put(&mut self, what: &str, r: &egui::Response) -> bool {
        self.buttons.push((what.to_owned(), r.rect));
        r.clicked()
    }

    fn talk(&self, with: u32) -> Talk {
        let quests = self.quests.iter().filter(|q| q.1.times > 0);
        let carries = self.carries.iter().filter(|i| i.count > 0);
        Talk {
            with,
            who: Who {
                level: self.level,
                ..Who::default()
            },
            quests: quests.map(|(name, done)| (name.clone(), *done)).collect(),
            carries: carries.cloned().collect(),
            does: self.does.clone(),
            luck: self.luck,
        }
    }
}

impl EditorApp {
    /// The class the world has `w` by.
    fn class_in_world(&self, w: &Weenie) -> Option<u32> {
        match w {
            Weenie::Class(c) => Some(*c),
            Weenie::Symbol(s) => self.class_of(s),
        }
    }

    /// Ask the editor's world what `w` answers to the talk chosen, once what waits to reach it has.
    ///
    /// # Errors
    /// No world running, or one that doesn't take it.
    pub fn try_talk(&mut self, w: &Weenie) -> Result<(), String> {
        self.trying.about(w);
        if self.live.is_none() {
            return Err(self.say("talk.needs_live"));
        }
        if self.live_dirty {
            self.push_live()?;
        }
        let with = self.class_in_world(w);
        let with = with.ok_or_else(|| self.say("talk.no_class"))?;
        let talk = self.trying.talk(with);
        let doc = self.weenie_doc(w).flatten();
        let needs = self.say("talk.needs_live");
        let live = self.live.as_mut().ok_or(needs)?;
        let mark = live.converse(talk.clone())?;
        self.trying.asked = Some(Asked {
            of: w.clone(),
            talk,
            doc,
            mark,
        });
        self.trying.waiting = true;
        Ok(())
    }

    /// The answer to the talk asked, once the world has given it.
    fn talk_frame(&mut self) {
        let Some(asked) = self.trying.asked.as_ref().filter(|_| self.trying.waiting) else {
            return;
        };
        let answer = match self.live.as_ref() {
            Some(live) => live.conversed(asked.mark),
            None => Some(Err(self.say("talk.needs_live"))),
        };
        if let Some(answer) = answer {
            self.trying.waiting = false;
            self.trying.answer = Some(answer);
        }
    }

    /// Wait for the talk asked to be answered, as a script or a test does.
    ///
    /// # Errors
    /// No talk asked, or no world.
    pub fn wait_talk(&mut self) -> Result<Answered, String> {
        let asked = self.trying.asked.clone().ok_or("no talk was asked")?;
        let live = self.live.as_mut();
        let live = live.ok_or("the editor's world is not running")?;
        let said = live.wait_for_any(&lyceum_play::ANSWERS, asked.mark);
        said.ok_or("the editor's world did not answer")?;
        self.talk_frame();
        let answer = self.trying.answer.clone();
        answer.ok_or("the editor's world did not answer")?
    }

    /// The weenies `text` may mean, by class or name: those called just that first.
    fn things_called(&self, text: &str) -> Vec<(u32, String)> {
        let text = text.trim().to_lowercase();
        if text.is_empty() {
            return Vec::new();
        }
        let class = text.parse::<u32>().ok();
        let mut found: Vec<(bool, u32, String)> = Vec::new();
        for e in self.weenies.iter().filter(|e| e.keepable) {
            let name = e.name.to_lowercase();
            let is = matches!(&e.weenie, Weenie::Class(c) if Some(*c) == class);
            if is || (class.is_none() && name.contains(&text)) {
                if let Some(c) = self.class_in_world(&e.weenie) {
                    found.push((!is && name != text, c, e.name.clone()));
                }
            }
        }
        found.sort();
        found.truncate(OFFERED);
        found.into_iter().map(|(_, c, name)| (c, name)).collect()
    }

    /// What class `class` is called.
    fn class_called(&self, class: u32) -> String {
        let t = self.text.table();
        let own = self.weenie_entry(&Weenie::Class(class));
        let mut all = self.weenies.iter().filter(|e| e.pack);
        let e = own.or_else(|| all.find(|e| self.class_in_world(&e.weenie) == Some(class)));
        e.map_or_else(
            || t.fill("talk.class", &[("class", &class)]),
            |e| e.name.clone(),
        )
    }

    fn deed_words(&self, deed: &Deed) -> String {
        let t = self.text.table();
        match deed {
            Deed::Uses => t.get("talk.use").to_owned(),
            Deed::Gives(i) => t.fill("talk.gives", &[("what", &self.class_called(i.class))]),
            Deed::Says(text) | Deed::Tells(text) => t.fill("talk.say_words", &[("text", text)]),
            Deed::Answers(true) => t.get("talk.yes").to_owned(),
            Deed::Answers(false) => t.get("talk.no").to_owned(),
            Deed::Waits(s) => t.fill("talk.waits", &[("s", s)]),
            Deed::Kills => t.get("talk.kill").to_owned(),
        }
    }

    /// The fold over a weenie's emotes in which a talk with it is tried.
    pub(super) fn talk_section(
        &mut self,
        ui: &mut egui::Ui,
        w: &Weenie,
        doc: &SqlDoc,
        out: &mut Vec<UiAction>,
    ) {
        self.trying.about(w);
        self.trying.buttons.clear();
        self.talk_frame();
        let t = self.text.table();
        let head = egui::CollapsingHeader::new(t.get("talk.title"))
            .id_salt("talk")
            .show(ui, |ui| {
                ui.columns(2, |ui| {
                    self.talk_player(&mut ui[0], doc);
                    ui[1].with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        self.talk_ask(ui, w, out);
                        self.talk_answer(ui, w, doc, out);
                    });
                });
            });
        // They move until it is all open.
        if !head.fully_open() {
            self.trying.buttons.clear();
        }
        self.trying.put("title", &head.header_response);
        ui.add_space(4.0);
    }

    /// The button, or why there is none; a talk chosen another way than the one asked last is asked
    /// by itself.
    fn talk_ask(&mut self, ui: &mut egui::Ui, w: &Weenie, out: &mut Vec<UiAction>) {
        let t = self.text.table();
        let live = self.live.is_some();
        ui.horizontal(|ui| {
            let r = ui.add_enabled(live, egui::Button::new(t.get("talk.try")));
            let r = r.on_disabled_hover_text(t.get("talk.needs_live"));
            if self.trying.put("try", &r) {
                out.push(UiAction::Talk(w.clone()));
            }
            let again = ui.add_enabled(
                live && self.trying.answer.is_some(),
                egui::Button::new(t.get("talk.by_chance")),
            );
            let again = again.on_hover_text(t.get("talk.by_chance_hint"));
            if self.trying.put("chance", &again) {
                self.trying.luck = self.trying.luck.wrapping_add(1);
            }
            if self.trying.waiting {
                ui.spinner();
            }
        });
        if !live {
            ui.weak(t.get("talk.needs_live"));
        }
        if self.trying.waiting {
            ui.ctx().request_repaint();
        } else if let Some(asked) = self.trying.asked.as_ref().filter(|_| live) {
            if asked.of == *w && asked.talk != self.trying.talk(asked.talk.with) {
                out.push(UiAction::Talk(w.clone()));
            }
        }
    }

    /// What the player does, and who they are.
    fn talk_player(&mut self, ui: &mut egui::Ui, doc: &SqlDoc) {
        let t = self.text.table();
        ui.strong(t.get("talk.does"));
        let mut gone = None;
        for n in 0..self.trying.does.len() {
            ui.horizontal(|ui| {
                let words = self.deed_words(&self.trying.does[n]);
                ui.label(format!("{}. {words}", n + 1));
                let x = ui.small_button("×");
                if self.trying.put(&format!("undo:{n}"), &x) {
                    gone = Some(n);
                }
            });
        }
        if let Some(n) = gone {
            self.trying.does.remove(n);
        }
        ui.horizontal_wrapped(|ui| {
            for (key, deed) in [
                ("talk.use", Deed::Uses),
                ("talk.yes", Deed::Answers(true)),
                ("talk.no", Deed::Answers(false)),
                ("talk.wait", Deed::Waits(10)),
                ("talk.kill", Deed::Kills),
            ] {
                let r = ui.button(t.get(key));
                if self.trying.put(key, &r) {
                    self.trying.does.push(deed);
                }
            }
        });
        if let Some(text) = self.talk_typed(ui, 0, "talk.say") {
            self.trying.does.push(Deed::Says(text));
        }
        let give = self.talk_thing(ui, 1, "talk.give");
        let give = give.map(|class| Deed::Gives(Item { class, count: 1 }));
        self.trying.does.extend(give);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.strong(t.get("talk.level"));
            // Taken once it is typed or let go.
            let level = egui::DragValue::new(&mut self.trying.level).range(1..=275);
            ui.add(level.update_while_editing(false));
        });
        self.talk_quests(ui, doc);
        self.talk_things(ui, doc);
    }

    /// The quests they have done: those the script names, and any other typed.
    fn talk_quests(&mut self, ui: &mut egui::Ui, doc: &SqlDoc) {
        let t = self.text.table();
        ui.add_space(4.0);
        ui.strong(t.get("talk.quests"));
        let mut names = quests_named(doc);
        for own in self.trying.quests.keys() {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(own)) {
                names.push(own.clone());
            }
        }
        for name in names {
            let key = name.to_lowercase();
            let was = self.trying.quests.get(&key).copied();
            let mut done = was.unwrap_or(Done { times: 0, ago: 0 });
            ui.horizontal_wrapped(|ui| {
                let times = egui::DragValue::new(&mut done.times).range(0..=100_000);
                ui.add(times.update_while_editing(false));
                ui.label(t.fill("talk.times", &[("quest", &name)]));
                if done.times == 0 {
                    return;
                }
                let now = AGO.iter().find(|a| a.0 == done.ago).map_or("", |a| a.1);
                egui::ComboBox::from_id_salt(("talk ago", &key))
                    .selected_text(t.get(now))
                    .show_ui(ui, |ui| {
                        for (ago, words) in AGO {
                            ui.selectable_value(&mut done.ago, ago, t.get(words));
                        }
                    });
            });
            if done.times > 0 || was.is_some() {
                self.trying.quests.insert(key, done);
            }
        }
        if let Some(name) = self.talk_typed(ui, 2, "talk.other_quest") {
            let done = Done { times: 1, ago: 0 };
            self.trying
                .quests
                .entry(name.to_lowercase())
                .or_insert(done);
        }
    }

    /// The things they carry: those the script asks for, and any other.
    fn talk_things(&mut self, ui: &mut egui::Ui, doc: &SqlDoc) {
        let t = self.text.table();
        ui.add_space(4.0);
        ui.strong(t.get("talk.carries"));
        let mut all = things_named(doc);
        for i in &self.trying.carries {
            if !all.contains(&i.class) {
                all.push(i.class);
            }
        }
        for class in all {
            let had = self.trying.carries.iter().position(|i| i.class == class);
            let mut count = had.map_or(0, |n| self.trying.carries[n].count);
            ui.horizontal(|ui| {
                let field = egui::DragValue::new(&mut count).range(0..=100_000);
                ui.add(field.update_while_editing(false));
                ui.label(self.class_called(class));
            });
            match had {
                Some(n) => self.trying.carries[n].count = count,
                None if count > 0 => self.trying.carries.push(Item { class, count }),
                None => {}
            }
        }
        if let Some(class) = self.talk_thing(ui, 3, "talk.other_thing") {
            match self.trying.carries.iter_mut().find(|i| i.class == class) {
                Some(i) => i.count = i.count.max(1),
                None => self.trying.carries.push(Item { class, count: 1 }),
            }
        }
    }

    /// The field of what is `typed` there, and what was entered.
    fn talk_typed(&mut self, ui: &mut egui::Ui, typed: usize, hint: &str) -> Option<String> {
        let t = self.text.table();
        let text = &mut self.trying.typed[typed];
        let field = egui::TextEdit::singleline(text).hint_text(t.get(hint));
        let r = ui.add(field.desired_width(220.0));
        self.trying.buttons.push((hint.to_owned(), r.rect));
        let entered = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let text = self.trying.typed[typed].trim().to_owned();
        if !entered || text.is_empty() {
            return None;
        }
        self.trying.typed[typed].clear();
        Some(text)
    }

    /// The field of a thing by its class or some of its name, and the one chosen of those it may
    /// be: Enter takes the first.
    fn talk_thing(&mut self, ui: &mut egui::Ui, typed: usize, hint: &str) -> Option<u32> {
        let entered = self.talk_typed(ui, typed, hint);
        if let Some(text) = entered {
            return self.things_called(&text).first().map(|f| f.0);
        }
        let mut chosen = None;
        for (class, name) in self.things_called(&self.trying.typed[typed]) {
            let r = ui.selectable_label(false, format!("{name} ({class})"));
            if self.trying.put(&format!("{hint}:{class}"), &r) {
                chosen = Some(class);
            }
        }
        if chosen.is_some() {
            self.trying.typed[typed].clear();
        }
        chosen
    }

    /// The talk as the server had it, each set that ran a link to it.
    fn talk_answer(
        &mut self,
        ui: &mut egui::Ui,
        w: &Weenie,
        doc: &SqlDoc,
        out: &mut Vec<UiAction>,
    ) {
        let t = self.text.table();
        let Some(asked) = self.trying.asked.clone() else {
            return;
        };
        let answer = match self.trying.answer.clone() {
            None => return,
            Some(Err(why)) => {
                ui.colored_label(super::panels::mark::FAULT, why);
                return;
            }
            Some(Ok(answer)) => answer,
        };
        let same = asked
            .doc
            .as_deref()
            .is_some_and(|was| std::ptr::eq(was, doc) || *was == *doc);
        if !same {
            ui.weak(t.get("talk.changed_since"));
        }
        let sets = doc.emote_sets();
        for (n, deed) in asked.talk.does.iter().enumerate() {
            ui.add_space(4.0);
            ui.strong(t.fill("talk.you", &[("what", &self.deed_words(deed))]));
            let mut last = None;
            for step in answer.steps.iter().filter(|s| s.deed == n) {
                let line = step.line.as_ref();
                let own = line.filter(|l| same && l.class == asked.talk.with);
                let set = own.and_then(|l| l.set).filter(|s| *s < sets.len());
                if let Some(s) = set.filter(|_| set != last) {
                    let link = ui.link(self.set_words(doc, sets[s].emote));
                    if self.trying.put(&format!("set:{s}"), &link) {
                        out.push(UiAction::EditWeenie(w.clone(), Some(format!("emote:{s}"))));
                    }
                }
                last = set;
                ui.indent(("talk step", n), |ui| {
                    for heard in &step.heard {
                        ui.label(heard_words(&t, heard));
                    }
                    if !step.heard.is_empty() {
                        return;
                    }
                    let action = set.zip(own).and_then(|(s, l)| {
                        let actions = doc.actions(&sets[s]);
                        actions.get(l.action).copied()
                    });
                    match (action, line) {
                        (Some(a), _) => {
                            let words = self.action_line(doc, a);
                            ui.weak(words);
                        }
                        (None, Some(l)) => {
                            ui.weak(t.fill("talk.does_something", &[("who", &l.name)]));
                        }
                        (None, None) => {}
                    }
                });
            }
            for u in answer.undone.iter().filter(|u| u.deed == n) {
                ui.colored_label(super::panels::mark::FAULT, why_words(&t, u.why));
            }
        }
        match answer.ended {
            Ended::Asked => {
                ui.horizontal(|ui| {
                    for (key, yes) in [("talk.yes", true), ("talk.no", false)] {
                        let r = ui.button(t.get(key));
                        if self.trying.put(&format!("answer:{yes}"), &r) {
                            self.trying.does.push(Deed::Answers(yes));
                        }
                    }
                });
            }
            Ended::Unfinished => {
                ui.weak(t.get("talk.unfinished"));
            }
            Ended::Done if answer.steps.is_empty() && answer.undone.is_empty() => {
                ui.weak(t.get("talk.nothing"));
            }
            Ended::Done => {}
        }
        let news = news(&t, &answer);
        if !news.is_empty() {
            ui.add_space(4.0);
            ui.strong(t.get("talk.after"));
            for one in news {
                ui.label(one);
            }
        }
    }
}

/// What the player has or is afterward that they hadn't or weren't.
fn news(t: &Table, a: &Answered) -> Vec<String> {
    let mut out = Vec::new();
    for q in &a.quests {
        out.push(match q.after {
            None => t.fill("talk.quest_gone", &[("quest", &q.name)]),
            Some(n) => t.fill("talk.quest_done", &[("quest", &q.name), ("n", &n)]),
        });
    }
    for i in &a.items {
        let key = if i.change < 0 {
            "talk.lost"
        } else {
            "talk.got"
        };
        let n = i.change.unsigned_abs();
        out.push(t.fill(key, &[("n", &n), ("what", &i.name)]));
    }
    for (key, n) in [
        ("talk.experience", a.experience),
        ("talk.luminance", a.luminance),
    ] {
        if n != 0 {
            out.push(t.fill(key, &[("n", &n)]));
        }
    }
    if a.level.0 != a.level.1 {
        out.push(t.fill("talk.new_level", &[("n", &a.level.1)]));
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a talk tried in Lyceum's weenie editor)
    use super::*;

    #[test]
    fn a_scripts_things_are_those_it_names_but_for_what_it_hands_out() {
        let doc = SqlDoc::parse(
            "INSERT INTO `weenie_properties_emote` (`object_Id`, `category`, `probability`, `weenie_Class_Id`)\n\
             VALUES (9, 6 /* Give */, 1, 273);\n\n\
             SET @parent_id = LAST_INSERT_ID();\n\n\
             INSERT INTO `weenie_properties_emote_action` (`emote_Id`, `order`, `type`, `weenie_Class_Id`)\n\
             VALUES (@parent_id, 0, 3 /* Give */, 300)\n     , (@parent_id, 1, 5, 400);\n",
        );
        assert_eq!(things_named(&doc), [273, 400]);
    }

    #[test]
    fn another_weenie_is_talked_with_from_the_start() {
        let mut t = Trying::default();
        t.about(&Weenie::Class(1));
        t.does.push(Deed::Answers(true));
        t.about(&Weenie::Class(1));
        assert_eq!(t.does, [Deed::Uses, Deed::Answers(true)]);
        t.about(&Weenie::Class(2));
        assert_eq!(t.does, [Deed::Uses]);
    }

    #[test]
    fn everything_a_talk_shows_has_words_in_the_text() {
        let text = include_str!("../lyceum-text.toml");
        let own = include_str!("conversation.rs");
        let own = own.split("#[cfg(test)]").next().unwrap();
        let table: toml::Table = text.parse().unwrap();
        for key in own.split("\"talk.").skip(1) {
            let key = key.split('"').next().unwrap();
            assert!(table["talk"].get(key).is_some(), "talk.{key}");
        }
    }
}
