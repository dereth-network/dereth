//! What is asked for a new update of the person's own world: what it is called, and its month.

use egui::{vec2, Frame, Id, Key, Margin, Modal, Modifiers, Ui};
use lyceum_annals::words::{dated, read_month};
use lyceum_foundry::update::month_after;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Offer;

use crate::draw;
use crate::world::World;

/// How many months are offered, from the one after the last.
const MONTHS: usize = 12;

/// What the person wants of it.
pub(crate) enum Did {
    /// Nothing yet.
    Asks,
    /// It is to be made: its name, and its month as `2003-08`.
    Make(String, String),
    Cancel,
}

/// The little form, open over the window.
#[derive(Debug)]
pub(crate) struct NewUpdate {
    title: String,
    month: String,
    /// The world's last month; none comes before it.
    last: String,
    form: FormState,
    /// It was just opened: the keyboard goes to the name.
    first: bool,
    /// It is being made.
    makes: bool,
    /// Why it couldn't be.
    failed: Option<String>,
}

impl NewUpdate {
    /// Asks for the one after the last month of `world`.
    pub fn of(world: &World) -> Self {
        let last = world.months.get(world.last());
        let last = last.map_or_else(String::new, |m| format!("{:04}-{:02}", m.year, m.month));
        let mut form = FormState::default();
        (form.names, form.from) = (76.0, 0.0);
        Self {
            title: String::new(),
            month: month_after(&last).unwrap_or_default(),
            last,
            form,
            first: true,
            makes: false,
            failed: None,
        }
    }

    /// It couldn't be made, and why.
    pub fn failed(&mut self, why: &str) {
        self.makes = false;
        self.failed = Some(draw::capital(why));
    }

    /// Whether it is being made.
    pub fn makes(&self) -> bool {
        self.makes
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Did {
        // What is being typed is let go of first.
        let types = self.form.is_typing() && ctx.text_edit_focused();
        let escape = |i: &mut egui::InputState| i.consume_key(Modifiers::NONE, Key::Escape);
        if !self.makes && !types && ctx.input_mut(escape) {
            return Did::Cancel;
        }
        let frame = Frame::popup(&ctx.global_style()).inner_margin(Margin::symmetric(8, 14));
        Modal::new(Id::new("new update"))
            .frame(frame)
            .show(ctx, |ui| self.asks(ui))
            .inner
    }

    fn asks(&mut self, ui: &mut Ui) -> Did {
        let look = Look::of(ui);
        ui.set_width(380.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            draw::say(ui, "New Update", theme::title(), look.text);
        });
        if self.makes {
            ui.disable();
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let name = Field::new("update name", "Name").nothing("Such as Winter Festival");
        let name = match self.first {
            true => name.focus(),
            false => name,
        };
        let name = name.text(ui, &mut self.form, &self.title);
        self.first &= !name.here;
        if let Some(title) = name.set {
            title.trim().clone_into(&mut self.title);
            self.failed = None;
        }
        let last = self.last.clone();
        let read = |text: &str| -> Result<String, String> {
            let month = read_month(text).ok_or("Type a month and a year, such as August 2003")?;
            if month < last {
                let last = dated(&last).unwrap_or_default();
                return Err(format!(
                    "The last update is in {last}. Choose that month or a later one"
                ));
            }
            Ok(month)
        };
        // Those that what is typed begins; with nothing typed, all of them.
        let next = |typed: &str| -> Vec<Offer<'_>> {
            let typed = typed.trim().to_lowercase();
            let first = month_after(&last);
            let all = std::iter::successors(first, |m| month_after(m)).take(MONTHS);
            let all = all.filter_map(|m| dated(&m));
            let all = all.filter(|m| m.to_lowercase().starts_with(&typed));
            all.map(Offer::new).collect()
        };
        let month = Field::new("update month", "Month").offers(&next);
        let is = dated(&self.month).unwrap_or_default();
        let month = month.text_as(ui, &mut self.form, &is, read).set;
        let chose = month.is_some();
        if let Some(month) = month {
            self.month = month;
            self.failed = None;
        }
        if let Some(why) = &self.failed {
            let why = egui::RichText::new(why).font(theme::text());
            let why = egui::Label::new(why.color(look.ask.ink)).wrap();
            Frame::new()
                .inner_margin(Margin::symmetric(8, 0))
                .show(ui, |ui| ui.add(why));
        }
        let typed = self.form.typed("Name").unwrap_or(&self.title);
        let can = !typed.trim().is_empty() && !self.month.is_empty() && !self.makes;
        let mut did = Did::Asks;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            ui.add_space(PAD);
            let words = if self.makes {
                "Creating…"
            } else {
                "Create Update"
            };
            let pressed = draw::main_button(ui, words, can).clicked();
            // Enter that chose a month out of the list only did that.
            let entered = enter && !chose;
            // What is typed and can't be taken says so at its line.
            if can && (pressed || entered) && !self.form.is_typing() {
                did = Did::Make(self.title.clone(), self.month.clone());
            }
            if ui.button("Cancel").clicked() {
                did = Did::Cancel;
            }
        });
        if let Did::Make(..) = did {
            (self.makes, self.failed) = (true, None);
        }
        did
    }
}
