//! The artwork of a world's own, a list for each sort of it: what each is called, how it looks and
//! what uses it. There it gets another name, and there it is removed when nothing needs it.

use std::collections::BTreeSet;
use std::sync::Arc;

use dereth_artwork::symbol::Kind;
use dereth_rules::appearance::LookFiles as _;
use egui::{
    pos2, vec2, Align, Button, CornerRadius, Id, Key, Label, Layout, Rect, Response, RichText,
    ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, WidgetType,
};
use lyceum_annals::tell::count;
use lyceum_annals::Act;
use lyceum_looks::{start, Body, DatFiles};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::theme::{self, Look, PAD};
use lyceum_widgets::Image;

use super::look::{self, hash};
use super::send::note;
use super::{Among, Looked, Page};
use crate::art::users::{self, Used, Users};
use crate::art::{Own, Sort};
use crate::doer::Order;
use crate::draw;
use crate::icons::Looks;
use crate::job::Slot;
use crate::panel::{Now, Wish};

/// How high the line of one is, and its picture.
const HIGH: f32 = 54.0;
const SIDE: f32 = 46.0;
/// How many points wide the picture is made.
const POINTS: u32 = 96;
/// How many of what uses one are named.
const FEW: usize = 3;

/// The page of one sort of it.
pub(crate) struct Artworks {
    pub sort: Sort,
    form: FormState,
    /// The one that gets another name, and what had the keyboard when that began: its field.
    naming: Option<(users::Which, Option<Option<Id>>)>,
    used: Slot<u64, Arc<Used>>,
}

impl std::fmt::Debug for Artworks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Artworks")
            .field("sort", &self.sort)
            .finish_non_exhaustive()
    }
}

impl Sort {
    /// What a list of them is called.
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Look => "Looks",
            Self::Texture => "Textures",
            Self::Model => "Models",
            Self::Icon => "Icons",
            Self::Borrowed => "Borrowed Looks",
        }
    }

    /// What one of them is called.
    const fn word(self) -> &'static str {
        match self {
            Self::Look => "Look",
            Self::Texture => "Texture",
            Self::Model => "Model",
            Self::Icon => "Icon",
            Self::Borrowed => "Borrowed Look",
        }
    }
}

impl Artworks {
    pub fn new(sort: Sort) -> Self {
        Self {
            sort,
            form: FormState::default(),
            naming: None,
            used: Slot::default(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, now: &Now<'_>) {
        let inner = ui.max_rect().shrink2(vec2(PAD * 2.0, PAD));
        let mut page = draw::area(ui, inner);
        let ui = &mut page;
        ui.spacing_mut().item_spacing.y = 6.0;
        draw::title(ui, self.sort.words());
        if let Some(why) = look::why_not(now) {
            return note(ui, why);
        }
        let brings = match self.sort {
            Sort::Look | Sort::Borrowed => {
                note(
                    ui,
                    "To add one, select a creature, armor or clothing and press Edit Look or \
                     Borrow Look.",
                );
                None
            }
            Sort::Texture => Some(("Import Texture…", Page::Texture(None, None))),
            Sort::Model => Some(("Import Model…", Page::Model(None, None))),
            Sort::Icon => Some(("Import Icon…", Page::Icon(None, None))),
        };
        if let Some((words, to)) = brings {
            if ui.add(Button::new(words)).clicked() {
                now.wish(Wish::Open(to));
            }
        }
        let picture = Arc::clone(now.picture);
        self.used.want(now.jobs, &now.picture.revision, move || {
            Arc::new(users::of(&picture))
        });
        // What was typed elsewhere since changes little of it, and it is known again in a moment.
        let used = self.used.get().cloned();
        let is_known = self.used.has(&now.picture.revision);
        let art = now.picture.art();
        let all: Vec<&Own> = (art.listed(self.sort).into_iter())
            .filter(|o| usize::from(o.place.layer) <= now.at)
            .collect();
        if all.is_empty() {
            return drop(draw::weak(ui, "None yet."));
        }
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("artwork")
            .auto_shrink(false)
            .show_rows(ui, HIGH, all.len(), |ui, rows| {
                for own in &all[rows] {
                    let users = used.as_ref().and_then(|u| u.get(&which(own)));
                    self.line(ui, now, own, (users, is_known));
                }
            });
    }

    /// The line of `own`, whose users are these; whether they are so now.
    fn line(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        own: &Own,
        (users, is_known): (Option<&Users>, bool),
    ) {
        let size = vec2(ui.available_width(), HIGH);
        let layout = Layout::right_to_left(Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.add_space(12.0);
            // What another world brings is changed there.
            if !now.world.annals.layers[usize::from(own.place.layer)].others {
                self.does(ui, now, own, (users, is_known));
            }
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
            let at = Rect::from_min_size(pos2(rect.min.x, rect.min.y + 4.0), vec2(SIDE, SIDE));
            pictured(ui, now, own, at);
            let words = rect
                .with_min_x(at.max.x + 10.0)
                .with_min_y(rect.min.y + 7.0);
            let layout = Layout::top_down(Align::Min);
            let mut words = ui.new_child(UiBuilder::new().max_rect(words).layout(layout));
            words.spacing_mut().item_spacing.y = 2.0;
            self.words(&mut words, now, own, users);
        });
    }

    /// What it is called and what uses it.
    fn words(&mut self, ui: &mut Ui, now: &Now<'_>, own: &Own, users: Option<&Users>) {
        let look = Look::of(ui);
        if let Some((_, begun)) = self.naming.as_mut().filter(|n| n.0 == which(own)) {
            self.form
                .about(("name", own.place.clone(), own.name.clone()));
            (self.form.names, self.form.from) = (60.0, 0.0);
            let enter = begun.is_some() && ui.input(|i| i.key_pressed(Key::Enter));
            let mut field = Field::new("name", "Name");
            if begun.is_none() {
                field = field.focus();
            }
            let answer = field.text(ui, &mut self.form, &own.title);
            let has = ui.memory(|m| m.focused());
            if enter || *begun.get_or_insert(has) != has {
                self.naming = None;
            }
            if let Some(name) = answer.set {
                match own.called(&now.view(), &name) {
                    Ok(act) => now.order(Order::Do(act), false),
                    Err(why) => now.wish(Wish::Warn(why)),
                }
            }
            return;
        }
        let title = RichText::new(&own.title)
            .font(theme::text())
            .color(look.text);
        ui.add(Label::new(title).truncate());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for w in now.files.wrong(now).iter().flat_map(|all| all.iter()) {
                if w.place.as_ref() == Some(&own.place) && w.name.as_ref() == Some(&own.name) {
                    let said = RichText::new(draw::capital(&w.said));
                    let said = said.font(theme::text()).color(look.ask.ink);
                    ui.add(Label::new(said).truncate());
                    return;
                }
            }
            match users {
                None => drop(draw::weak(ui, "Used by…")),
                Some(users) if users.is_empty() => drop(draw::weak(ui, "Not used")),
                Some(users) => used_by(ui, now, own, users),
            }
            if let Some(lent) = &own.lent {
                draw::weak(
                    ui,
                    format!("· From {}", super::borrow::from_month(&lent.from)),
                );
            }
            let month = usize::from(own.place.layer);
            if month != now.at {
                draw::weak(ui, format!("· Added in {}", now.month(month)));
            }
        });
    }

    /// What can be done with it, from the right.
    fn does(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        own: &Own,
        (users, is_known): (Option<&Users>, bool),
    ) {
        let busy = now.is_busy();
        let free = users.is_some_and(Users::is_empty) && is_known;
        let remove = button(ui, free && !busy, "Remove", own);
        if remove.clicked() {
            match own.gone(&now.view()) {
                Ok(act) => now.order(Order::Do(act), true),
                Err(why) => now.wish(Wish::Warn(why)),
            }
        }
        if let Some(users) = users.filter(|u| !u.is_empty()) {
            let its = named(now, users);
            let is_look = matches!(own.sort, Sort::Look | Sort::Borrowed);
            remove.on_disabled_hover_text(match is_look && users.art.is_empty() {
                true => format!("In use. Give {its} another look first."),
                false => format!("Used by {its}. Change that first."),
            });
        }
        if button(ui, !busy, "Rename", own).clicked() {
            self.naming = Some((which(own), None));
        }
        if own.sort == Sort::Look && button(ui, true, "Edit", own).clicked() {
            now.wish(Wish::Open(look_of(own)));
        }
    }
}

/// The picture of `own`, at `at`.
fn pictured(ui: &Ui, now: &Now<'_>, own: &Own, at: Rect) {
    let seen = ui.interact(at, ui.id().with(("picture", which(own))), Sense::hover());
    let words = format!("Picture of {}", own.title);
    seen.widget_info(|| WidgetInfo::labeled(WidgetType::Image, true, &words));
    let ground = Look::of(ui).panel;
    ui.painter()
        .rect_filled(at, CornerRadius::same(theme::ROUND), ground);
    if let Some(image) = image(now, own) {
        image.paint(ui.painter(), at);
    }
}

/// The artwork whose rows `acts` write, as it is with the changes in.
pub(crate) fn of<'a>(now: &'a Now<'_>, acts: &[&Act]) -> Vec<&'a Own> {
    let layers = &now.world.annals.layers;
    let written: BTreeSet<(&str, &str)> = acts
        .iter()
        .flat_map(|a| {
            a.what
                .paths()
                .into_iter()
                .map(move |path| (a.month.as_str(), path))
        })
        .collect();
    let all = Sort::ALL
        .into_iter()
        .flat_map(|s| now.picture.art().listed(s));
    let is = |o: &&Own| {
        let month = layers[usize::from(o.place.layer)].id.as_str();
        written.contains(&(month, o.place.path.as_str()))
    };
    all.filter(is).collect()
}

/// Shows `all`, each with its picture, and where it is to be changed.
pub(crate) fn show(ui: &mut Ui, now: &Now<'_>, all: &[&Own]) {
    let mut area = draw::area(ui, ui.max_rect().shrink2(vec2(PAD, 4.0)));
    ScrollArea::vertical()
        .id_salt("artwork of a change")
        .auto_shrink(false)
        .show_rows(&mut area, HIGH, all.len(), |ui, rows| {
            for own in &all[rows] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(SIDE, HIGH), Sense::hover());
                    let at = Rect::from_center_size(rect.center(), vec2(SIDE, SIDE));
                    pictured(ui, now, own, at);
                    if draw::link(ui, &own.title).clicked() {
                        now.wish(Wish::Open(match own.sort {
                            Sort::Look => look_of(own),
                            Sort::Borrowed => Page::Art(Sort::Look),
                            sort => Page::Art(sort),
                        }));
                    }
                    draw::weak(ui, own.sort.word());
                });
            }
        });
}

fn which(own: &Own) -> users::Which {
    (own.place.clone(), own.sort, own.name.clone())
}

/// A button for what is done to `own`, called so by whoever reads the window aloud: every line has
/// one.
fn button(ui: &mut Ui, can: bool, does: &str, own: &Own) -> Response {
    let r = ui.add_enabled(can, Button::new(does));
    let words = format!("{does} {}", own.title);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, can, &words));
    r
}

fn look_of(own: &Own) -> Page {
    Page::Look(Looked::Own(own.place.clone(), own.name.clone()))
}

/// The first of what uses one, and how many more there are.
fn named(now: &Now<'_>, users: &Users) -> String {
    let view = now.view();
    let things = users.things.iter();
    let things = things.map(|i| now.picture.words.title(&view, *i, now.at));
    let art = users.art.iter().map(|o| o.title.clone());
    let all: Vec<String> = art
        .chain(things)
        .chain(users.files.iter().cloned())
        .collect();
    let some = all[..all.len().min(FEW)].join(", ");
    match all.len().saturating_sub(FEW) {
        0 => some,
        more => format!("{some} and {more} more"),
    }
}

/// What uses `own`, each to go to.
fn used_by(ui: &mut Ui, now: &Now<'_>, own: &Own, users: &Users) {
    draw::weak(ui, "Used by");
    let mut first = true;
    let mut next = |ui: &mut Ui| {
        if !std::mem::take(&mut first) {
            draw::weak(ui, "·");
        }
    };
    for o in users.art.iter().take(FEW) {
        next(ui);
        if o.sort != Sort::Look {
            draw::weak(ui, &o.title);
        } else if draw::link(ui, &o.title).clicked() {
            now.wish(Wish::Open(look_of(o)));
        }
    }
    if let Some(more) = users.art.len().checked_sub(FEW).filter(|n| *n > 0) {
        next(ui);
        draw::weak(ui, format!("{more} more"));
    }
    for file in &users.files {
        next(ui);
        draw::weak(ui, file);
    }
    if users.things.is_empty() {
        return;
    }
    next(ui);
    let one = users.things.first().filter(|_| users.things.len() == 1);
    let words = match one {
        Some(item) => now.picture.words.title(&now.view(), *item, now.at),
        None => count(users.things.len(), "entry"),
    };
    if draw::link(ui, &words).clicked() {
        now.wish(Wish::Open(Page::of(Among {
            title: own.title.clone(),
            items: users.things.iter().copied().collect(),
            fields: users.fields.iter().cloned().collect(),
            ..Among::default()
        })));
    }
}

/// How `own` looks.
fn image(now: &Now<'_>, own: &Own) -> Option<Image> {
    let id = own.id?;
    if matches!(own.sort, Sort::Texture | Sort::Icon) {
        return now.icon(Looks::Picture(id));
    }
    let mut shapes = now.shapes.borrow_mut();
    let given = shapes.given(now).ok().flatten()?;
    let key = hash(&("artwork", given.n, id, hash(&own.text)));
    let (sort, lent) = (own.sort, own.lent.clone());
    shapes.small((key, POINTS), move || {
        given.wardrobe.read(|files| match (sort, &lent) {
            (_, Some(lent)) => {
                let of = |kind| lent.ids.get(&kind).copied();
                let (setup, table) = (of(Kind::Setup), of(Kind::Clothing));
                // A creature stands in its own look; of what people wear only that is
                // seen.
                match (of(Kind::MotionTable).and(setup), table) {
                    (Some(setup), Some(table)) => {
                        let under = of(Kind::Palette);
                        let scheme = files.clothing(table);
                        let scheme =
                            scheme.and_then(|t| t.palette_templates.keys().next().copied());
                        Some(start::on(files, setup, table, scheme, Some(0.5), under))
                    }
                    (Some(setup), None) => Some(start::alone(setup)),
                    (None, Some(table)) => piece(files, table),
                    (None, None) => setup.map(start::alone),
                }
            }
            (Sort::Look, None) => piece(files, id),
            _ => Some(start::alone(id)),
        })
    })
}

/// What the clothing table `table` puts on a body, for a picture of it in a list.
fn piece(files: &DatFiles, table: u32) -> Option<Body> {
    let body = start::worn(files, table)?;
    Some(start::only_covered(files, table, body))
}
