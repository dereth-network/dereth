//! The icon items have in a color of a look.

use egui::{vec2, Sense, Ui, WidgetInfo, WidgetType};
use lyceum_foundry::clothing_edit::{self as edit, Named};
use lyceum_widgets::tick::tick;

use super::{links, writes, Facts, Looking, Scheme, LINE};
use crate::art::Own;
use crate::draw;
use crate::icons::{choose, Looks};
use crate::page::icon::{Colored, IconFor};
use crate::page::Page;
use crate::panel::{Now, Wish};

/// Its side: as large as in a pack.
pub(super) const SIDE: f32 = 32.0;

impl Looking {
    /// The icon of the scheme `s`, and what can be done to it, or to that of every color; `called` is
    /// what the color is called.
    pub(super) fn icon(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        (own, facts): (&Own, &Facts),
        (s, called): (&Scheme, &str),
    ) {
        if s.out {
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(LINE);
            draw::weak(ui, "Icon");
            match s.icon {
                0 => drop(draw::weak(ui, "The item's own")),
                id => {
                    let (rect, r) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::hover());
                    let words = format!("Icon in {called}");
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Image, true, &words));
                    if let Some(image) = now.icon(Looks::Picture(id)) {
                        image.paint(ui.painter(), rect);
                    }
                }
            }
        });
        let all: Vec<u32> = (facts.schemes.iter().filter(|s| !s.out))
            .map(|s| s.number)
            .collect();
        if all.len() > 1 {
            let words = format!("Change icon of all {} colors", all.len());
            tick(ui, &mut self.icons, &words);
        }
        if now.is_busy() {
            return;
        }
        let of = || Colored {
            place: own.place.clone(),
            name: own.name.clone(),
            schemes: match self.icons {
                true => all.clone(),
                false => vec![s.number],
            },
            called: called.to_owned(),
        };
        let sets = |icon: Option<&Named>| {
            let new = edit::set_icon(Some(&own.text), &own.name, &of().schemes, icon);
            writes(now, own, new);
        };
        let has = |of: &dyn Fn(&Scheme) -> bool| match self.icons {
            true => facts.schemes.iter().any(|s| !s.out && of(s)),
            false => of(s),
        };
        links(ui, |ui| {
            if draw::link(ui, "Choose Icon…").clicked() {
                let chooses = choose::Choose::of_look(of(), s.icon);
                now.wish(Wish::Icon(Box::new(chooses)));
            }
            if draw::link(ui, "Import Icon…").clicked() {
                now.wish(Wish::Open(Page::Icon(None, Some(IconFor::Look(of())))));
            }
            if has(&|s| s.icon != 0) && draw::link(ui, "Clear Icon").clicked() {
                sets(Some(&Named::Id(0)));
            }
            if has(&|s| s.icon_said) && draw::link(ui, "Reset Icon").clicked() {
                sets(None);
            }
        });
    }
}
