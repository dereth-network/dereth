//! Where in the world a value of a form is: what a person calls that place, under the value, and the
//! map a press away. A portal's destination is such a value, and so is whatever names a thing that
//! stands somewhere.

use egui::Ui;
use lyceum_annals::stands::{own, said, Point};
use lyceum_annals::typing::Row;
use lyceum_annals::words::Spot;
use lyceum_annals::{ItemId, Read, Val, View};
use lyceum_widgets::aside;
use lyceum_widgets::field::FormState;

use crate::page::Among;
use crate::panel::{Now, Wish};
use crate::stands::called;
use crate::thing::{value, Thing};

/// Where a value is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Whereabouts {
    /// It says a point itself.
    At(Point),
    /// It names a thing, which stands there.
    Of(ItemId, Point),
}

impl Whereabouts {
    /// Where the value `v` at `spot` is in the month at `at`, in a row whose other fields `row`
    /// gives; `names` is the thing it names.
    pub fn of<'v>(
        view: &View<'_>,
        (spot, v): (Spot<'_>, Val<'v>),
        row: Row<'_, 'v>,
        names: Option<ItemId>,
        at: usize,
    ) -> Option<Self> {
        let by_name = || {
            let item = names?;
            Some(Self::Of(item, own(view, item, at)?))
        };
        said(view, spot, v, row).map(Self::At).or_else(by_name)
    }

    /// Where `thing` leads: the first place that one of its fields says, other than its own.
    pub fn of_thing(now: &Now<'_>, thing: &Thing) -> Option<Self> {
        let view = now.view();
        let own = own(&view, thing.item, thing.month);
        let row = |f: &str| value(&view, &thing.state, f);
        let mut all = thing.state.fields.iter().filter_map(|f| {
            let spot = Spot::whole(thing.kind, view.name(f.name));
            said(&view, spot, view.value(f.value), &row)
        });
        all.find(|p| Some(*p) != own).map(Self::At)
    }

    /// Says it under the line of `form` that was drawn last, and does what is pressed there.
    pub fn show(self, ui: &mut Ui, form: &FormState, now: &Now<'_>) {
        if aside(ui, form, &self.called(now), "Show on Map") {
            self.go(now);
        }
    }

    /// What a person calls the place.
    fn called(self, now: &Now<'_>) -> String {
        let (Self::At(point) | Self::Of(_, point)) = self;
        called(now.sight.borrow_mut().atlas(now), point)
    }

    /// Has the map show it.
    pub fn go(self, now: &Now<'_>) {
        let name = self.called(now);
        let (Self::At(point) | Self::Of(_, point)) = self;
        // A thing that stands where the value says is shown itself.
        let view = now.view();
        let there = |t: &ItemId| own(&view, *t, now.at) == Some(point);
        let item = match self {
            Self::At(_) => now.thing.filter(there),
            Self::Of(item, _) => Some(item),
        };
        now.wish(match item {
            Some(item) => Wish::Map(Among {
                title: name,
                items: vec![item],
                ..Among::default()
            }),
            None => Wish::Spot(point, name),
        });
    }
}
