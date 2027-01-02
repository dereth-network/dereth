//! What can be done to a thing, or to many at once, as a menu offers it and a command does it.

use egui::{Button, Ui};
use lyceum_annals::tell::count;
use lyceum_annals::timeline::Seen;
use lyceum_annals::untie::untied;
use lyceum_annals::{ItemId, What};

use crate::page::rule::about;
use crate::page::{recipe, Among, Making, Page};
use crate::panel::{Now, Wish};
use crate::playing::Ask;
use crate::thing::Thing;

/// Something done to things as they stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    TakeOut,
    PutBack,
    Bring,
    Another,
    Uses,
    /// Goes to the recipes it is used in, and those that make it.
    Recipes,
    /// Goes to where it stands in the world, or to whatever stands as one of it.
    Show,
    /// Puts down another of what it is, where the pointer or the keys say.
    Put,
    /// Plays the month with it along, or where it stands.
    See,
    /// Has it along whenever a month is played.
    Along,
    CopyNumber,
}

impl Verb {
    /// What a menu says for it, of so `many` things.
    fn words(self, now: &Now<'_>, many: usize) -> String {
        let month = now.month(now.at);
        match self {
            Self::TakeOut => format!("Remove from {month} Onward"),
            Self::PutBack => "Revert to Previous Month".to_owned(),
            Self::Bring => format!("Move to {month}"),
            Self::Another => "Duplicate".to_owned(),
            Self::Uses => "Find References".to_owned(),
            Self::Recipes => "Show Recipes".to_owned(),
            Self::Show => "Show on Map".to_owned(),
            Self::Put => "Place on Map".to_owned(),
            Self::See => "View in Game".to_owned(),
            Self::Along => "Add to Starting Inventory".to_owned(),
            Self::CopyNumber if many == 1 => "Copy ID".to_owned(),
            Self::CopyNumber => "Copy IDs".to_owned(),
        }
    }

    /// Whether it changes the month, which has to be one of the world's own then.
    pub fn changes(self) -> bool {
        use Verb::{Another, Bring, Put, PutBack, TakeOut};
        matches!(self, TakeOut | PutBack | Bring | Another | Put)
    }

    /// Whether it can be done to `thing`.
    pub fn can(self, thing: &Thing) -> bool {
        if self.changes() && thing.others {
            return false;
        }
        match self {
            Self::TakeOut => thing.can_edit(),
            // Nothing is before the start, and nothing before what a month brought itself.
            Self::PutBack => match thing.seen {
                Seen::New | Seen::Changed => thing.month > 0,
                Seen::Removed => thing.month > 0 && thing.life.present_at(thing.month),
                _ => false,
            },
            Self::Bring => matches!(thing.seen, Seen::Later(_)),
            Self::Show | Self::Put => thing.stands,
            Self::See => thing.stands && thing.is_here(),
            Self::Along => thing.carries && thing.is_here(),
            Self::Recipes => thing.crafts,
            Self::Another | Self::Uses | Self::CopyNumber => true,
        }
    }

    /// Does it to `items`.
    pub fn does(self, now: &Now<'_>, items: &[ItemId]) {
        let things = || items.iter().filter_map(|i| now.look(*i));
        match self {
            Self::TakeOut | Self::PutBack | Self::Bring => {
                let mut all: Vec<What> = things()
                    .filter(|t| self.can(t))
                    .map(|t| {
                        let item = t.own.clone();
                        match self {
                            // Nothing is before the start to put it back to.
                            Self::TakeOut if t.seen == Seen::New && now.at > 0 => {
                                What::PutBack { item }
                            }
                            Self::TakeOut => What::TakeOut { item },
                            Self::PutBack => What::PutBack { item },
                            _ => What::Bring { item },
                        }
                    })
                    .collect();
                if self == Self::TakeOut {
                    let gone: Vec<ItemId> =
                        things().filter(|t| self.can(t)).map(|t| t.item).collect();
                    all.extend(untied(&now.view(), now.picture.refs(), &gone, now.at));
                }
                match all.len() {
                    0 => {}
                    1 => now.act(all.remove(0), true),
                    _ => now.act(What::Several(all), true),
                }
            }
            Self::Another => {
                let Some(t) = things().next() else { return };
                match another(now, &t) {
                    Some(what) => now.act(what, true),
                    // It goes by a name, which only a person can give.
                    None => now.wish(Wish::Open(Page::Make(Making {
                        kind: Some(t.kind),
                        like: Some(t.item),
                    }))),
                }
            }
            Self::Uses => {
                if let Some(t) = things().next() {
                    now.wish(Wish::Open(Page::list(format!("uses:\"{}\"", t.own))));
                }
            }
            Self::Recipes => {
                if let Some(t) = things().next().filter(|t| t.crafts) {
                    recipe::go(now, &t);
                }
            }
            Self::Show => {
                let all: Vec<ItemId> = things().filter(|t| t.stands).map(|t| t.item).collect();
                let title = match (&all[..], things().next()) {
                    ([_], Some(one)) => one.title.clone(),
                    _ => count(all.len(), "selected entry"),
                };
                if !all.is_empty() {
                    now.wish(Wish::Map(Among {
                        title,
                        items: all,
                        ..Among::default()
                    }));
                }
            }
            Self::Put => {
                if let Some(t) = things().next().filter(|t| t.stands) {
                    now.wish(Wish::Put(t.item));
                }
            }
            Self::See => {
                if let Some(t) = things().next().filter(|t| self.can(t)) {
                    now.wish(Wish::Play(Ask::See(t.item)));
                }
            }
            Self::Along => {
                let all: Vec<_> = things().filter(|t| self.can(t)).collect();
                let said = match &all[..] {
                    [] => return,
                    [one] => format!("{} added to the starting inventory.", one.title),
                    _ => format!(
                        "{} added to the starting inventory.",
                        count(all.len(), "item")
                    ),
                };
                now.wish(Wish::Along(all.iter().map(|t| t.own.clone()).collect()));
                now.wish(Wish::Say(said));
            }
            Self::CopyNumber => {
                let all: Vec<String> = things()
                    .map(|t| crate::thing::number_of(&t.own).to_owned())
                    .collect();
                let said = match &all[..] {
                    [one] => format!("Copied {one}"),
                    _ => format!("Copied {}", count(all.len(), "ID")),
                };
                now.wish(Wish::Copy(all.join("\n")));
                now.wish(Wish::Say(said));
            }
        }
    }
}

/// Another thing like `thing`, under a number nothing has; `None` for one that has no number.
fn another(now: &Now<'_>, thing: &Thing) -> Option<What> {
    let kind = &now.schema().kinds[usize::from(thing.kind)];
    let view = now.view();
    let number = view.new_number(thing.kind)?;
    let first = kind.item.split(' ').next().unwrap_or(&kind.name);
    let item = format!("{first} {number}");
    Some(What::Make {
        fields: view.named_apart(&item, Some(&thing.own), now.at, Vec::new()),
        like: Some(thing.own.clone()),
        item,
    })
}

/// What stands placements on the ground that was changed under them.
pub(crate) const PUT_ON_GROUND: &str = "Put on the Ground";

/// The lines of a menu for `items`, the first of them the one it was asked of.
pub(crate) fn menu(ui: &mut Ui, now: &Now<'_>, items: &[ItemId]) {
    lines(ui, now, items, false);
}

/// The same for placements the map shows, which needn't be shown there again.
pub(crate) fn menu_on_map(ui: &mut Ui, now: &Now<'_>, items: &[ItemId]) {
    lines(ui, now, items, true);
}

fn lines(ui: &mut Ui, now: &Now<'_>, items: &[ItemId], on_map: bool) {
    let Some(first) = items.first().and_then(|i| now.look(*i)) else {
        return;
    };
    if items.len() > 1 {
        let one = if on_map { "placement" } else { "entry" };
        ui.weak(count(items.len(), one));
        if !now.is_others() && ui.button("Bulk Edit…").clicked() {
            let among = Among {
                title: count(items.len(), &format!("selected {one}")),
                items: items.to_vec(),
                ..Among::default()
            };
            now.wish(Wish::Open(Page::Rule(about(now, "", Some(&among)))));
        }
    }
    let line = |ui: &mut Ui, verb: Verb| {
        if verb.can(&first) && ui.add(Button::new(verb.words(now, items.len()))).clicked() {
            verb.does(now, items);
        }
    };
    if !on_map {
        line(ui, Verb::Show);
    }
    if items.len() == 1 {
        if !on_map {
            line(ui, Verb::Put);
        } else if Verb::Put.can(&first) && ui.button("Place Another").clicked() {
            Verb::Put.does(now, items);
        }
        line(ui, Verb::Uses);
        line(ui, Verb::Recipes);
        line(ui, Verb::Another);
    }
    line(ui, Verb::CopyNumber);
    let off = now.hangs.among(now, items);
    if !off.is_empty() && !now.is_others() {
        ui.separator();
        let r = ui.button(PUT_ON_GROUND);
        let r = r.on_hover_text("Moves it up or down to where the ground is now");
        if r.clicked() {
            now.hangs.put(now, &off);
        }
    }
    if now.play.is_some() {
        ui.separator();
        if items.len() == 1 {
            line(ui, Verb::See);
        }
        line(ui, Verb::Along);
    }
    let ends = [Verb::PutBack, Verb::Bring, Verb::TakeOut];
    if ends.iter().any(|v| v.can(&first)) {
        ui.separator();
    }
    for verb in ends {
        line(ui, verb);
    }
}
