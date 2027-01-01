//! Colors for a look that has none: those of the game's armor, which color what has dye areas or is
//! drawn as the game's own armor is.

use egui::Ui;
use lyceum_annals::{Act, ItemId, Turn, What};
use lyceum_foundry::clothing_edit as edit;
use lyceum_looks::start;

use super::{does, id_in, links, Facts, Looking, UNDER};
use crate::art::Own;
use crate::page::send::note;
use crate::panel::Now;
use crate::thing::Thing;

/// The colors a look gets that has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Takes {
    /// The look of the game's they are from.
    pub table: u32,
    /// Who wears it.
    pub who: Vec<ItemId>,
}

/// What has to be said of `thing` for the colors of its look to be seen on it, when it isn't.
pub(super) fn under(now: &Now<'_>, thing: &Thing) -> Option<Turn> {
    let has = id_in(now, thing, UNDER).is_some_and(|id| id != 0);
    if has || !now.schema().can_have(thing.kind, UNDER) {
        return None;
    }
    let worn = i64::from(start::WORN).into();
    now.picture.turn(thing, UNDER, Some(worn))
}

impl Takes {
    /// What the file of a look says, which says `text`, once the look `name` has them.
    ///
    /// # Errors
    /// It has colors already.
    pub fn with(&self, text: &str, name: &str) -> Result<String, String> {
        let text = edit::take_colors(Some(text), name, self.table)?;
        text.ok_or_else(|| "nothing would be left of it".to_owned())
    }

    /// What else there is to change for a look in the month at `at`: who wears it in that month, for
    /// the colors to be seen on them.
    pub fn sets(&self, now: &Now<'_>, at: usize) -> Vec<What> {
        let who = self.who.iter().filter(|_| at == now.at);
        let all = who.filter_map(|item| {
            let thing = now.look(*item).filter(|t| t.can_edit())?;
            let (fields, item) = (vec![under(now, &thing)?], thing.own.clone());
            Some(What::Set { item, fields })
        });
        all.collect()
    }
}

impl Looking {
    /// The colors `own` gets with the first thing on it that is dyed.
    pub(super) fn takes_of(&mut self, now: &Now<'_>, own: &Own, facts: &Facts) -> Option<Takes> {
        let table = facts.takes?;
        let who = own.id.and_then(|id| self.wear(now, id));
        let who = who.map(|all| all.to_vec()).unwrap_or_default();
        Some(Takes { table, who })
    }

    /// What stands in the place of the colors of `own`, and how it gets some.
    pub(super) fn no_colors(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own, facts: &Facts) {
        note(ui, "This look has no colors to choose from.");
        let Some(takes) = self.takes_of(now, own, facts) else {
            return;
        };
        if !facts.parts.iter().any(|p| p.dyed) {
            return note(ui, "To add colors, import a model with dye areas.");
        }
        let pressed = links(ui, |ui| crate::draw::link(ui, "Add Colors").clicked());
        if pressed && !now.is_busy() {
            does(now, added(now, own, &takes));
        }
    }
}

/// The look `own` with the colors `takes`.
fn added(now: &Now<'_>, own: &Own, takes: &Takes) -> Result<Act, String> {
    let text = takes.with(&own.text, &own.name)?;
    let act = own.change(&now.view(), Some(text));
    let mut all = vec![act.what];
    all.extend(takes.sets(now, usize::from(own.place.layer)));
    Ok(Act {
        what: What::Several(all),
        ..act
    })
}
