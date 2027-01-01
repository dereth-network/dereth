//! The Tables tab's Clothing page: the packs' own clothing looks
//! ([`lyceum_foundry::clothing_edit`]), each a copy of one the world has, given other colors and
//! other parts.
//!
//! The page lists them, and starts a new one from any clothing look by the names of the weenies
//! that wear it. One opened is drawn on a body it dresses, in one of its color schemes at a
//! shade, turning as the weenie editor's preview does. Below that:
//!
//! - **Colors:** its color schemes by the server's names. The one chosen is dyed: a color every
//!   color of it takes the hue of, and a brightness. A new scheme starts as the one chosen.
//! - **Parts:** what it puts on each part of the body. The one chosen is taken from another
//!   clothing look, by its picture, or given a model and textures by their ids.
//!
//! What the pack changes is marked, and "As it was" takes the change away. Every change is one
//! step of the history.

use std::collections::BTreeSet;

use dereth_client_contract::overlay::PreviewSpace;
use dereth_primitives::DataId;
use dereth_rules::appearance::{self as rules, LookFiles};
use lyceum_foundry::clothing::recolored;
use lyceum_foundry::clothing_edit::{self as edit, Dye, Left, Named, PartChange, Said, Undyed};
use lyceum_foundry::content::PropertyKind;
use lyceum_foundry::edit::{Op, Weenie};
use lyceum_foundry::source::{NewRecord, Target};
use lyceum_foundry::symbol::Kind;
use lyceum_looks::start::{self, name_of, PARTS};

use super::appearance::{label_of, swatches, Preview, CLOTHING_CELL, GRID_HEIGHT};
use super::form::FormEdit;
use super::EditorApp;
use crate::text::Table as Words;

/// The page's own preview space, beside the weenie editor's.
pub const SPACE: PreviewSpace = PreviewSpace::ToolSecond;

/// The preview's side, the pictures' popout and the lists' widths, in points.
const SIDE: f32 = 220.0;
const POPOUT: f32 = 430.0;
const NAME: f32 = 180.0;

/// The most clothing looks a search lists at once.
const LOOKS_SHOWN: usize = 60;

/// The page's state.
#[derive(Debug, Default)]
pub struct ClothingView {
    /// The clothing look opened, by its symbol (`pack:name`).
    pub open: Option<String>,
    /// What it is drawn on and in: a body it dresses, one of its color schemes, and a shade.
    pub body: Option<u32>,
    pub scheme: Option<u32>,
    pub shade: f64,
    /// The part chosen.
    pub part: Option<u32>,
    pub preview: Preview,
    /// A new one's name, and the clothing look it starts as.
    pub new: (String, Option<u32>),
    /// A dye being chosen, written once the mouse lets go: its scheme.
    held: Option<(u32, Dye)>,
    find: String,
    /// What was drawn last, by name: what a test clicks.
    pub drawn: Vec<(String, egui::Rect)>,
}

/// A pack's own clothing look.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub pack: usize,
    pub symbol: String,
    /// Its name in its pack.
    pub name: String,
    pub file: std::path::PathBuf,
    /// Its number, once it has one.
    pub id: Option<u32>,
}

/// A change of the clothing look opened.
#[derive(Debug, Clone, PartialEq)]
enum Change {
    Delete,
    Dye(u32, Undyed, Dye),
    /// A scheme as the look it is a copy of has it, or taken out.
    Leave(u32, Left),
    Part(u32, u32, Option<PartChange>),
}

/// A record as it is typed: an id, or a pack's own by its name; `None` for neither.
fn typed(s: &str) -> Option<Named> {
    let s = s.trim();
    if let Some(id) = lyceum_foundry::sql_ids::number(s) {
        return Some(Named::Id(id));
    }
    let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-:".contains(c);
    (!s.is_empty() && s.chars().all(name)).then(|| Named::Symbol(s.to_owned()))
}

impl EditorApp {
    /// The packs' own clothing looks, in the packs' order.
    #[must_use]
    pub fn own_clothing(&self) -> Vec<Own> {
        let lock = &self.session.compiled().lock;
        let mut out = Vec::new();
        for (pack, p) in self.session.packs().iter().enumerate() {
            for r in &p.records {
                let NewRecord::Clothing(c) = &r.item else {
                    continue;
                };
                let Target::New(symbol) = &c.target else {
                    continue;
                };
                out.push(Own {
                    pack,
                    symbol: symbol.clone(),
                    name: symbol.split_once(':').map_or("", |(_, n)| n).to_owned(),
                    file: r.at.file.clone(),
                    id: lock.get(Kind::Clothing, symbol),
                });
            }
        }
        out
    }

    /// Open clothing look `symbol` on the Clothing page.
    pub fn open_clothing(&mut self, symbol: &str) {
        self.tables.page = super::tables_tab::Page::Clothing;
        let v = &mut self.tables.clothing;
        v.open = Some(symbol.to_owned());
        v.part = None;
        v.held = None;
    }

    /// A copy of clothing look `like` made in the pack being edited, named after `words`. Its
    /// symbol.
    ///
    /// # Errors
    /// Words with no name in them, or a records file that doesn't take it.
    pub fn copy_clothing(&mut self, words: &str, like: u32) -> Result<String, String> {
        let stem = name_of(words);
        if stem.is_empty() {
            return Err(self.say("clothing.no_name"));
        }
        let pack = self.session.packs()[self.session.target()].name.clone();
        let taken: BTreeSet<String> = self.own_clothing().into_iter().map(|o| o.symbol).collect();
        let name = std::iter::once(stem.clone())
            .chain((2..).map(|n| format!("{stem}-{n}")))
            .find(|n| !taken.contains(&format!("{pack}:{n}")))
            .unwrap_or(stem);
        let file = self.records_file(edit::FILE);
        let was = self.session.rows_text(&file);
        // A copy of the pack's own is a copy of what that is a copy of, and its changes.
        let text = match self.session.symbol_of(Kind::Clothing, like) {
            None => edit::copy(was.as_deref(), &name, like)?,
            Some(_) => return Err(self.say("clothing.own_copy")),
        };
        self.apply(&Op::WriteTables { file, text }, false)?;
        Ok(format!("{pack}:{name}"))
    }

    /// Weenie `w` given a copy of its clothing look `like` to change, open on the Clothing page:
    /// whether it was.
    pub(super) fn clothing_of_its_own(
        &mut self,
        w: &Weenie,
        name: &str,
        like: u32,
        body: u32,
    ) -> bool {
        let made = self.copy_clothing(name, like).and_then(|symbol| {
            let property = FormEdit::Property {
                kind: PropertyKind::DataId,
                id: rules::id::CLOTHING_BASE,
                value: Some(format!("{{{{clothing:{symbol}}}}}")),
            };
            self.form_edit(w, &property).map(|()| symbol)
        });
        match made {
            Ok(symbol) => {
                self.open_clothing(&symbol);
                self.tables.clothing.body = Some(body);
                true
            }
            Err(why) => {
                self.panels.message = why;
                false
            }
        }
    }

    /// What a row names record `id` of `kind` by: its symbol when a pack made it.
    fn record_named(&self, kind: Kind, id: u32) -> Named {
        let own = self.session.symbol_of(kind, id);
        own.map_or(Named::Id(id), Named::Symbol)
    }

    /// The Clothing page.
    pub(super) fn clothing_page(&mut self, ui: &mut egui::Ui, t: &Words, pack: &str) {
        self.tables.clothing.drawn.clear();
        let all = self.own_clothing();
        let open = self.tables.clothing.open.clone();
        match open.and_then(|s| all.iter().find(|o| o.symbol == s).cloned()) {
            Some(own) => self.clothing_card(ui, t, &own),
            None => {
                self.tables.clothing.open = None;
                self.clothing_list(ui, t, pack, &all);
            }
        }
    }

    fn clothing_list(&mut self, ui: &mut egui::Ui, t: &Words, pack: &str, all: &[Own]) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t.get("clothing.new"));
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.tables.clothing.new.0)
                    .hint_text(t.get("clothing.name_hint"))
                    .desired_width(150.0),
            );
            self.drew("new name", r.rect);
            ui.label(t.get("tables.like"));
            let from = self.tables.clothing.new.1;
            if let Some(id) = self.clothing_search(ui, t, from) {
                self.tables.clothing.new.1 = Some(id);
            }
            let (words, like) = self.tables.clothing.new.clone();
            let ready = !name_of(&words).is_empty();
            let r = ui.add_enabled(
                ready && like.is_some(),
                egui::Button::new(t.get("tables.add")),
            );
            self.drew("add", r.rect);
            if let (true, Some(like)) = (r.clicked(), like) {
                match self.copy_clothing(&words, like) {
                    Ok(symbol) => {
                        self.tables.clothing.new = Default::default();
                        self.open_clothing(&symbol);
                    }
                    Err(why) => self.panels.message = why,
                }
            }
        });
        ui.weak(t.fill("clothing.about", &[("pack", &pack)]));
        ui.separator();
        if all.is_empty() {
            ui.label(t.get("clothing.none"));
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("tables-clothing")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("tables-clothing-grid")
                    .striped(true)
                    .show(ui, |ui| {
                        for own in all {
                            let worn = self.worn_by(own);
                            if !self.shown(&format!("{} {}", own.symbol, worn.join(" "))) {
                                continue;
                            }
                            let r = ui.selectable_label(false, &own.name);
                            self.drew(&format!("open {}", own.name), r.rect);
                            if r.clicked() {
                                self.open_clothing(&own.symbol);
                            }
                            ui.weak(&self.session.packs()[own.pack].name);
                            ui.weak(match worn.is_empty() {
                                true => t.get("clothing.unworn").to_owned(),
                                false => label_of(&worn).unwrap_or_default(),
                            });
                            ui.end_row();
                        }
                    });
            });
    }

    /// Where control `name` was drawn, for a test to find.
    fn drew(&mut self, name: &str, rect: egui::Rect) {
        self.tables.clothing.drawn.push((name.to_owned(), rect));
    }

    /// The names of the weenies that wear `own`.
    fn worn_by(&self, own: &Own) -> Vec<String> {
        let mut names: Vec<String> = self
            .weenies
            .iter()
            .filter(|w| own.id.is_some() && w.clothing_base == own.id)
            .map(|w| w.name.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// A clothing look of the files chosen by the names of the weenies that wear it, or by its
    /// id.
    fn clothing_search(&mut self, ui: &mut egui::Ui, t: &Words, now: Option<u32>) -> Option<u32> {
        let shown = match now {
            Some(id) => self.clothing_look_words(id),
            None => t.get("clothing.choose").to_owned(),
        };
        let mut chosen = None;
        let r = egui::ComboBox::from_id_salt("clothing-like")
            .selected_text(shown)
            .width(260.0)
            .height(GRID_HEIGHT)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.tables.clothing.find)
                        .hint_text(t.get("clothing.find")),
                );
                let want = self.tables.clothing.find.trim().to_lowercase();
                let names = self.clothing_names();
                let found: Vec<(u32, String)> = names
                    .iter()
                    .filter(|(id, _)| *id >> 24 == 0x10)
                    .filter(|(id, n)| {
                        want.is_empty()
                            || format!("0x{id:08x}").contains(&want)
                            || n.iter().any(|x| x.to_lowercase().contains(&want))
                    })
                    .take(LOOKS_SHOWN)
                    .map(|(id, n)| {
                        // By the name that was found.
                        let hit = n.iter().find(|x| x.to_lowercase().contains(&want));
                        let name = hit.or(n.first()).cloned().unwrap_or_default();
                        (*id, format!("{name} (0x{id:08X})"))
                    })
                    .collect();
                for (id, words) in found {
                    if self.session.symbol_of(Kind::Clothing, id).is_some() {
                        continue;
                    }
                    if ui.selectable_label(now == Some(id), words).clicked() {
                        chosen = Some(id);
                    }
                }
                // One nothing wears, by its id.
                let id = lyceum_foundry::sql_ids::number(&want).filter(|id| {
                    !self.clothing_names().contains_key(id)
                        && self.look_files().clothing(*id).is_some()
                });
                if let Some(id) = id {
                    if ui.selectable_label(false, format!("0x{id:08X}")).clicked() {
                        chosen = Some(id);
                    }
                }
                if chosen.is_some() {
                    ui.close();
                }
            });
        self.drew("like", r.response.rect);
        if chosen.is_some() {
            self.tables.clothing.find.clear();
        }
        chosen
    }

    /// The server's name for color scheme `k`.
    fn scheme_name(&self, k: u32) -> String {
        self.schema
            .as_ref()
            .and_then(|s| s.value("PaletteTemplate", k))
            .map_or_else(|| k.to_string(), super::fields::spaced)
    }

    /// Whose body `setup` is: the sexes and heritages of a character that has it, or its number.
    fn body_name(&mut self, t: &Words, setup: u32) -> String {
        let of = start::people(self.look_files(), setup);
        match of.as_slice() {
            [] => format!("0x{setup:08X}"),
            [(heritage, sex)] => format!("{heritage} {sex}"),
            [(_, sex), ..] => t.fill("clothing.human", &[("sex", sex)]),
        }
    }

    /// Part `n` of body `setup` by its name, where a character has that body.
    fn part_name(&mut self, t: &Words, setup: u32, n: u32) -> String {
        match start::part(self.look_files(), setup, n) {
            Some(name) => t.get(&format!("clothing.part_{name}")).to_owned(),
            None => t.fill("clothing.part_n", &[("n", &n)]),
        }
    }

    /// The clothing look opened.
    #[allow(clippy::too_many_lines)]
    fn clothing_card(&mut self, ui: &mut egui::Ui, t: &Words, own: &Own) {
        let r = ui.link(t.get("clothing.back"));
        self.drew("back", r.rect);
        if r.clicked() {
            self.tables.clothing.open = None;
        }
        let text = self.session.rows_text(&own.file);
        let mine = own.pack == self.session.target();
        let said = edit::said(text.as_deref(), &own.name).unwrap_or_default();
        let worn = self.worn_by(own);
        let mut change: Option<Change> = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(&own.name);
            if let Some(like) = said.like {
                let words = self.clothing_look_words(like);
                ui.weak(t.fill("clothing.copy_of", &[("look", &words)]));
            }
            if mine {
                // One a weenie wears can't go.
                let r = ui.add_enabled(worn.is_empty(), egui::Button::new(t.get("tables.delete")));
                self.drew("delete", r.rect);
                if r.on_disabled_hover_text(t.get("clothing.still_worn"))
                    .clicked()
                {
                    change = Some(Change::Delete);
                }
            }
        });
        if !mine {
            ui.weak(t.get("clothing.other_pack"));
        }
        match label_of(&worn) {
            None => ui.weak(t.get("clothing.unworn")),
            Some(names) => ui.weak(t.fill("clothing.worn_by", &[("names", &names)])),
        };
        let table = own
            .id
            .and_then(|id| Some((id, self.look_files().clothing(id)?)));
        let Some((id, table)) = table else {
            // A frame or two behind the change that made it.
            ui.weak(t.get("appearance.reading"));
            ui.ctx().request_repaint();
            return;
        };
        ui.separator();
        // The body, scheme and part chosen, those that are still there.
        let bodies: Vec<u32> = table.clothing_bases.keys().map(|k| k.0).collect();
        let v = &mut self.tables.clothing;
        v.body = v
            .body
            .filter(|b| bodies.contains(b))
            .or(bodies.first().copied());
        let schemes: Vec<u32> = table.palette_templates.keys().copied().collect();
        v.scheme = v.scheme.filter(|s| schemes.contains(s));
        let v = &self.tables.clothing;
        let (body, scheme, shade) = (v.body, v.scheme, v.shade);
        ui.horizontal_top(|ui| {
            let drawn = body.map(|b| {
                start::on(
                    self.look_files(),
                    b,
                    id,
                    scheme,
                    scheme.map(|_| shade),
                    None,
                )
            });
            let about = t.get("appearance.turn");
            let preview = &mut self.tables.clothing.preview;
            preview.show(ui, SIDE, SPACE, drawn, about);
            ui.vertical(|ui| {
                egui::Grid::new("clothing-on")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(t.get("clothing.body"));
                        let now = body.map_or_else(String::new, |b| self.body_name(t, b));
                        let r = egui::ComboBox::from_id_salt("clothing-body")
                            .selected_text(now)
                            .width(NAME)
                            .height(GRID_HEIGHT)
                            .show_ui(ui, |ui| {
                                for b in &bodies {
                                    let words = self.body_name(t, *b);
                                    if ui.selectable_label(body == Some(*b), words).clicked() {
                                        self.tables.clothing.body = Some(*b);
                                        self.tables.clothing.part = None;
                                    }
                                }
                            });
                        self.drew("body", r.response.rect);
                        ui.end_row();
                        ui.label(t.get("clothing.shade"));
                        let r = ui
                            .add(
                                egui::Slider::new(&mut self.tables.clothing.shade, 0.0..=1.0)
                                    .step_by(0.01)
                                    .fixed_decimals(2),
                            )
                            .on_hover_text(t.get("appearance.shade"));
                        self.drew("shade", r.rect);
                        ui.end_row();
                    });
                ui.add_space(6.0);
                self.dye_controls(ui, t, own, &said, mine, &mut change);
            });
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("clothing-card")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    self.schemes_list(&mut cols[0], t, (own, id), &schemes, &said, mine);
                    if let Some(body) = body {
                        let on = (body, &*table);
                        self.parts_list(&mut cols[1], t, on, &said, mine, &mut change);
                    }
                });
            });
        if let Some(c) = change {
            if let Err(why) = self.clothing_change(own, c) {
                self.panels.message = why;
            }
        }
    }

    /// The colors scheme `scheme` of the clothing look `said` is a copy of starts from.
    fn undyed(&mut self, said: &Said, scheme: u32) -> Option<Undyed> {
        start::undyed(self.look_files(), said.like?, scheme)
    }

    /// The scheme of the look `said` is a copy of that scheme `n` of it starts as.
    fn starts_as(&mut self, own: &Own, said: &Said, n: u32) -> Option<u32> {
        let written = self.session.packs()[own.pack].records.iter();
        let mut written = written.filter_map(|r| match &r.item {
            NewRecord::Clothing(c) if matches!(&c.target, Target::New(s) if *s == own.symbol) => {
                c.schemes.iter().find(|s| s.scheme == n)?.like
            }
            _ => None,
        });
        let from = written.next().unwrap_or(n);
        self.undyed(said, from).map(|u| u.like)
    }

    /// The scheme chosen: its color and its brightness, as it was, taken out, and a new one like
    /// it.
    fn dye_controls(
        &mut self,
        ui: &mut egui::Ui,
        t: &Words,
        own: &Own,
        said: &Said,
        mine: bool,
        change: &mut Option<Change>,
    ) {
        let Some(n) = self.tables.clothing.scheme else {
            ui.weak(t.get("clothing.choose_scheme"));
            return;
        };
        let name = self.scheme_name(n);
        ui.strong(t.fill("clothing.scheme", &[("name", &name), ("n", &n)]));
        if !mine {
            return;
        }
        let from = self.starts_as(own, said, n);
        let from = from.and_then(|k| self.undyed(said, k));
        let written = said.schemes.get(&n).and_then(|(d, _)| *d);
        let plain = Dye {
            tint: None,
            brightness: 1.0,
        };
        let held = self.tables.clothing.held.filter(|(k, _)| *k == n);
        let mut dye = held.map_or(written.unwrap_or(plain), |(_, d)| d);
        let was = dye;
        if from.as_ref().is_some_and(|f| !f.sets.is_empty()) {
            ui.horizontal(|ui| {
                ui.label(t.get("clothing.color"));
                // Gray where it has none of its own.
                let mut rgb = dye.tint.map_or([128; 3], |t| {
                    let [_, r, g, b] = t.to_be_bytes();
                    [r, g, b]
                });
                let r = ui
                    .color_edit_button_srgb(&mut rgb)
                    .on_hover_text(t.get("clothing.color_tip"));
                self.drew("color", r.rect);
                if r.changed() {
                    dye.tint = Some(u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]));
                }
                if dye.tint.is_some() {
                    let r = ui.small_button(t.get("clothing.own_hue"));
                    self.drew("own hue", r.rect);
                    if r.on_hover_text(t.get("clothing.own_hue_tip")).clicked() {
                        dye.tint = None;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t.get("clothing.brightness"));
                let r = ui.add(
                    egui::Slider::new(&mut dye.brightness, 0.2..=2.0)
                        .step_by(0.05)
                        .fixed_decimals(2),
                );
                self.drew("brightness", r.rect);
            });
        } else {
            ui.weak(t.get("clothing.no_colors"));
        }
        if dye != was {
            self.tables.clothing.held = Some((n, dye));
        }
        // Written once, when the mouse lets go: each write is a step of the history.
        if let Some((_, dye)) = self.tables.clothing.held.filter(|(k, _)| *k == n) {
            if !ui.input(|i| i.pointer.any_down()) {
                self.tables.clothing.held = None;
                if let Some(from) = from.clone() {
                    if dye != written.unwrap_or(plain) {
                        *change = Some(if dye == plain && from.like == n {
                            Change::Leave(n, Left::AsItWas)
                        } else {
                            Change::Dye(n, from, dye)
                        });
                    }
                }
            }
        }
        ui.horizontal(|ui| {
            // One the copy brought is put back; one made here goes.
            let brought = self.undyed(said, n).is_some();
            if said.schemes.contains_key(&n) && brought {
                let r = ui.button(t.get("clothing.as_it_was"));
                self.drew("scheme as it was", r.rect);
                if r.clicked() {
                    *change = Some(Change::Leave(n, Left::AsItWas));
                }
            }
            let r = ui.button(t.get("tables.take_out"));
            self.drew("scheme out", r.rect);
            if r.clicked() {
                *change = Some(Change::Leave(
                    n,
                    if brought { Left::Out } else { Left::Gone },
                ));
            }
        });
        let Some(from) = from else { return };
        ui.horizontal(|ui| {
            ui.label(t.get("clothing.new_scheme"));
            let have: BTreeSet<u32> = own
                .id
                .and_then(|id| self.look_files().clothing(id))
                .map(|c| c.palette_templates.keys().copied().collect())
                .unwrap_or_default();
            let named = super::fields::enum_values(self.schema.as_ref(), "PaletteTemplate");
            let mut free: Vec<(u32, String)> = named
                .into_iter()
                .filter(|(k, _)| *k > 0 && !have.contains(k))
                .collect();
            if free.is_empty() {
                // With no server's names, the numbers past the highest it has.
                let first = have.last().map_or(1, |k| k + 1);
                free = (first..first + 20).map(|k| (k, k.to_string())).collect();
            }
            let r = egui::ComboBox::from_id_salt("clothing-new-scheme")
                .selected_text(t.get("clothing.choose_name"))
                .width(NAME)
                .height(GRID_HEIGHT)
                .show_ui(ui, |ui| {
                    for (k, name) in &free {
                        if ui.selectable_label(false, name).clicked() {
                            *change = Some(Change::Dye(*k, from.clone(), dye));
                        }
                    }
                });
            self.drew("new scheme", r.response.rect);
        });
    }

    /// Its color schemes, each by the server's name with its colors at the shade.
    fn schemes_list(
        &mut self,
        ui: &mut egui::Ui,
        t: &Words,
        (own, id): (&Own, u32),
        schemes: &[u32],
        said: &Said,
        mine: bool,
    ) {
        ui.strong(t.get("clothing.schemes"));
        if schemes.is_empty() {
            ui.weak(t.get("clothing.no_schemes"));
        }
        let shade = self.tables.clothing.shade;
        let now = self.tables.clothing.scheme;
        for k in schemes {
            let mut colors = self.scheme_colors(id, *k, shade);
            // A dye being chosen shows here before it is written.
            if let Some((_, d)) = self.tables.clothing.held.filter(|(n, _)| n == k) {
                let from = self.starts_as(own, said, *k);
                if let (Some(like), Some(from)) = (said.like, from) {
                    colors = self.scheme_colors(like, from, shade);
                    for c in &mut colors {
                        let argb = u32::from_be_bytes([0, c[0], c[1], c[2]]);
                        let [_, r, g, b] = recolored(argb, d.tint, d.brightness).to_be_bytes();
                        *c = [r, g, b];
                    }
                }
            }
            let name = self.scheme_name(*k);
            let r = ui
                .horizontal(|ui| {
                    swatches(ui, &colors[..colors.len().min(6)]);
                    let r = ui.selectable_label(now == Some(*k), name);
                    if said.schemes.contains_key(k) {
                        ui.weak(t.get("clothing.changed"));
                    }
                    r
                })
                .inner;
            self.drew(&format!("scheme {k}"), r.rect);
            if r.clicked() {
                self.tables.clothing.scheme = (now != Some(*k)).then_some(*k);
            }
        }
        let out: Vec<u32> = said
            .schemes
            .iter()
            .filter(|(_, (_, out))| *out)
            .map(|(k, _)| *k)
            .collect();
        if !out.is_empty() && mine {
            ui.add_space(6.0);
            ui.weak(t.get("clothing.taken_out"));
            for k in out {
                let name = self.scheme_name(k);
                ui.horizontal(|ui| {
                    ui.label(name);
                    let r = ui.small_button(t.get("clothing.put_back"));
                    self.drew(&format!("put back {k}"), r.rect);
                    if r.clicked() {
                        if let Err(why) = self.clothing_change(own, Change::Leave(k, Left::AsItWas))
                        {
                            self.panels.message = why;
                        }
                    }
                });
            }
        }
    }

    /// What it puts on each part of the body, and the part chosen to change.
    #[allow(clippy::too_many_lines)]
    fn parts_list(
        &mut self,
        ui: &mut egui::Ui,
        t: &Words,
        (body, table): (u32, &dereth_assets::motion::ClothingTable),
        said: &Said,
        mine: bool,
        change: &mut Option<Change>,
    ) {
        ui.strong(t.get("clothing.parts"));
        let effects = table.clothing_bases.get(&DataId(body));
        let effects = effects.map_or(&[][..], Vec::as_slice);
        let mut parts: BTreeSet<u32> = effects.iter().map(|e| e.part_num).collect();
        parts.extend(
            said.parts
                .iter()
                .filter(|(b, _)| *b == Named::Id(body))
                .map(|(_, p)| p),
        );
        let now = self.tables.clothing.part;
        parts.extend(now);
        for n in &parts {
            let name = self.part_name(t, body, *n);
            let e = effects.iter().find(|e| e.part_num == *n);
            ui.horizontal(|ui| {
                let r = ui.selectable_label(now == Some(*n), name);
                self.drew(&format!("part {n}"), r.rect);
                if r.clicked() {
                    self.tables.clothing.part = (now != Some(*n)).then_some(*n);
                }
                if e.is_none() {
                    ui.weak(t.get("clothing.bare"));
                }
                if said.parts.contains(&(Named::Id(body), *n)) {
                    ui.weak(t.get("clothing.changed"));
                }
            });
            if !mine || now != Some(*n) {
                continue;
            }
            ui.indent(("clothing-part", n), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(c) = self.take_part(ui, t, body, *n) {
                        *change = Some(Change::Part(body, *n, Some(c)));
                    }
                    if e.is_some() {
                        let r = ui.button(t.get("clothing.leave_bare"));
                        self.drew("bare", r.rect);
                        if r.on_hover_text(t.get("clothing.leave_bare_tip")).clicked() {
                            // One the copy didn't bring just goes.
                            let like = said.like.and_then(|l| self.look_files().clothing(l));
                            let brought = like.is_some_and(|l| {
                                let of = l.clothing_bases.get(&DataId(body));
                                of.is_some_and(|e| e.iter().any(|e| e.part_num == *n))
                            });
                            let bare = brought.then_some(PartChange::Bare);
                            *change = Some(Change::Part(body, *n, bare));
                        }
                    }
                    if said.parts.contains(&(Named::Id(body), *n)) {
                        let r = ui.button(t.get("clothing.as_it_was"));
                        self.drew("part as it was", r.rect);
                        if r.clicked() {
                            *change = Some(Change::Part(body, *n, None));
                        }
                    }
                });
                if let Some(e) = e {
                    if let Some(c) = self.part_by_id(ui, t, body, e) {
                        *change = Some(Change::Part(body, *n, Some(c)));
                    }
                }
            });
        }
        if !mine {
            return;
        }
        // Another part of the body, which it leaves bare now.
        let most = self.look_files().setup_parts(body).len();
        let most = if self.body_name(t, body).starts_with("0x") {
            most
        } else {
            most.min(PARTS.len())
        };
        let most = u32::try_from(most).unwrap_or(0);
        let r = egui::ComboBox::from_id_salt("clothing-add-part")
            .selected_text(t.get("clothing.add_part"))
            .width(NAME)
            .height(GRID_HEIGHT)
            .show_ui(ui, |ui| {
                for n in (0..most).filter(|n| !parts.contains(n)) {
                    let name = self.part_name(t, body, n);
                    if ui.selectable_label(false, name).clicked() {
                        self.tables.clothing.part = Some(n);
                    }
                }
            });
        self.drew("add part", r.response.rect);
    }

    /// Part `n` taken from another clothing look, chosen among those that put something on that
    /// part of the body, each drawn on it.
    fn take_part(&mut self, ui: &mut egui::Ui, t: &Words, body: u32, n: u32) -> Option<PartChange> {
        let mut chosen = None;
        let r = ui.button(t.get("clothing.take_from"));
        self.drew("take from", r.rect);
        egui::Popup::from_toggle_button_response(&r)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(POPOUT)
            .show(|ui| {
                ui.set_width(POPOUT);
                let find = &mut self.tables.clothing.find;
                super::panels::search_box(ui, find, t.get("pickers.search"));
                let Some(index) = self.clothing_index() else {
                    ui.weak(t.get("appearance.reading"));
                    ui.ctx().request_repaint();
                    return;
                };
                let want = self.tables.clothing.find.trim().to_lowercase();
                let names = self.clothing_names().clone();
                let on = |c: &dereth_assets::motion::ClothingTable| {
                    let of = c.clothing_bases.get(&DataId(body))?;
                    of.iter().find(|e| e.part_num == n).cloned()
                };
                let files = self.look_files();
                let list: Vec<u32> = index
                    .dressing(body)
                    .iter()
                    .copied()
                    .filter(|id| {
                        want.is_empty()
                            || format!("0x{id:08x}").contains(&want)
                            || names
                                .get(id)
                                .is_some_and(|n| n.iter().any(|x| x.to_lowercase().contains(&want)))
                    })
                    .filter(|id| files.clothing(*id).is_some_and(|c| on(&c).is_some()))
                    .collect();
                if list.is_empty() {
                    ui.weak(t.get("clothing.no_part"));
                }
                let gap = 4.0;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // a few columns
                let columns = (((ui.available_width() + gap) / (CLOTHING_CELL.x + gap)).floor()
                    as usize)
                    .max(1);
                let mut budget = super::PICTURES_A_FRAME;
                egui::ScrollArea::vertical()
                    .id_salt("clothing-take")
                    .max_height(GRID_HEIGHT)
                    .min_scrolled_height(GRID_HEIGHT)
                    .auto_shrink([false, true])
                    .show_rows(
                        ui,
                        CLOTHING_CELL.y,
                        list.len().div_ceil(columns),
                        |ui, rows| {
                            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                            for row in rows {
                                ui.horizontal(|ui| {
                                    for id in list.iter().skip(row * columns).take(columns) {
                                        let d = start::on(
                                            self.look_files(),
                                            body,
                                            *id,
                                            None,
                                            None,
                                            None,
                                        );
                                        let picture =
                                            self.look_picture(d.setup, &d.objdesc, &mut budget);
                                        let known = names.get(id).map(Vec::as_slice);
                                        let label = known.and_then(label_of);
                                        let r = super::pickers::cell(
                                            ui,
                                            CLOTHING_CELL,
                                            56.0,
                                            picture,
                                            Some(&label.unwrap_or_else(|| format!("{id:08X}"))),
                                            false,
                                        );
                                        self.drew(&format!("take {id:08X}"), r.rect);
                                        let about =
                                            super::appearance::clothing_about(known, *id, t);
                                        if r.on_hover_text(about).clicked() {
                                            chosen = self
                                                .look_files()
                                                .clothing(*id)
                                                .and_then(|c| on(&c));
                                        }
                                    }
                                });
                            }
                        },
                    );
                if chosen.is_some() {
                    ui.close();
                }
            });
        let e = chosen?;
        self.tables.clothing.find.clear();
        let textures = e.texture_effects.iter().map(|s| {
            let of = |id: DataId| self.record_named(Kind::SurfaceTexture, id.0);
            (of(s.old_texture), of(s.new_texture))
        });
        let textures = textures.collect();
        Some(PartChange::Wears(
            self.record_named(Kind::GfxObj, e.object_id.0),
            textures,
        ))
    }

    /// A part's model and the textures laid in the place of its own, each typed: an id, or a
    /// pack's own by its name.
    fn part_by_id(
        &mut self,
        ui: &mut egui::Ui,
        t: &Words,
        body: u32,
        e: &dereth_assets::motion::ObjectEffect,
    ) -> Option<PartChange> {
        let words = |n: &Named| match n {
            Named::Id(id) => format!("0x{id:08X}"),
            Named::Symbol(s) => s.clone(),
        };
        let model = self.record_named(Kind::GfxObj, e.object_id.0);
        let mut textures: Vec<(Named, Named)> = Vec::new();
        for s in &e.texture_effects {
            let of = |id: DataId| self.record_named(Kind::SurfaceTexture, id.0);
            textures.push((of(s.old_texture), of(s.new_texture)));
        }
        let mut out = None;
        let mut wrong = false;
        egui::Grid::new(("clothing-by-id", e.part_num)).show(ui, |ui| {
            ui.label(t.get("clothing.model"));
            let key = format!("clothing {body} {} model", e.part_num);
            if let Some(s) = self.words(ui, &key, &words(&model), 130.0) {
                match typed(&s) {
                    Some(m) => out = Some(PartChange::Wears(m, textures.clone())),
                    None => wrong = true,
                }
            }
            ui.end_row();
            let mut laid = start::textures(self.look_files().store(), e.object_id.0);
            // One laid in the place of a texture the model hasn't got is there all the same.
            for s in &e.texture_effects {
                if !laid.contains(&s.old_texture.0) {
                    laid.push(s.old_texture.0);
                }
            }
            for old in laid {
                ui.label(t.fill("clothing.texture", &[("id", &format!("0x{old:08X}"))]));
                let named = self.record_named(Kind::SurfaceTexture, old);
                let at = textures.iter().position(|(o, _)| *o == named);
                let now = at.map_or_else(|| words(&named), |i| words(&textures[i].1));
                let key = format!("clothing {body} {} {old:08X}", e.part_num);
                if let Some(s) = self.words(ui, &key, &now, 130.0) {
                    let mut all = textures.clone();
                    if let Some(i) = at {
                        all.remove(i);
                    }
                    // Left empty, the model's own shows.
                    if s.trim().is_empty() {
                        out = Some(PartChange::Wears(model.clone(), all));
                    } else if let Some(new) = typed(&s) {
                        if new != named {
                            all.push((named, new));
                        }
                        out = Some(PartChange::Wears(model.clone(), all));
                    } else {
                        wrong = true;
                    }
                }
                ui.end_row();
            }
        });
        if wrong {
            self.panels.message = t.get("clothing.not_an_id").to_owned();
        }
        out
    }

    /// Make `change` to clothing look `own`, as one step of the history.
    fn clothing_change(&mut self, own: &Own, change: Change) -> Result<(), String> {
        let was = self.session.rows_text(&own.file);
        let (text, name) = (was.as_deref(), own.name.as_str());
        let now = match &change {
            Change::Delete => edit::delete(text, name)?,
            Change::Dye(n, from, dye) => edit::dye(text, name, *n, from, *dye)?,
            Change::Leave(n, left) => edit::leave_scheme(text, name, *n, *left)?,
            Change::Part(body, n, c) => {
                edit::set_part(text, name, &Named::Id(*body), *n, c.as_ref())?
            }
        };
        if now != was {
            let file = own.file.clone();
            self.apply(&Op::WriteTables { file, text: now }, false)?;
        }
        match change {
            Change::Delete => self.tables.clothing.open = None,
            Change::Dye(n, ..) => self.tables.clothing.scheme = Some(n),
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's Clothing page)
    use super::*;

    #[test]
    fn an_id_or_a_name_is_read_as_typed() {
        assert_eq!(typed(" 0x01000ABC "), Some(Named::Id(0x0100_0ABC)));
        assert_eq!(typed("stripes"), Some(Named::Symbol("stripes".into())));
        assert_eq!(typed("Not one"), None);
        assert_eq!(typed(""), None);
    }

    /// Every label the page shows has words in the text.
    #[test]
    fn every_word_the_clothing_page_shows_is_in_the_text() {
        let t = crate::text::read(crate::text::BUILT_IN).unwrap();
        let code = include_str!("clothing_page.rs");
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        let keys: BTreeSet<&str> = code
            .split('"')
            .filter(|s| {
                let of = ["clothing.", "tables.", "appearance.", "pickers."];
                of.iter()
                    .any(|p| s.strip_prefix(p).is_some_and(|k| !k.is_empty()))
                    && !s.contains(['{', ' '])
            })
            .collect();
        assert!(keys.len() > 40, "{keys:?}");
        let parts = PARTS.map(|p| format!("clothing.part_{p}"));
        for k in keys.into_iter().chain(parts.iter().map(String::as_str)) {
            assert!(t.contains_key(k), "{k}");
        }
    }
}
