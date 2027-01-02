//! The artwork of a world's own, a list for each sort of it: what each is called, how it looks and
//! what uses it. There it gets another name, and there it is removed when nothing needs it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use dereth_artwork::symbol::Kind;
use dereth_rules::appearance::LookFiles as _;
use egui::{
    pos2, vec2, Align, Button, CornerRadius, Id, Key, Label, Layout, Rect, Response, RichText,
    ScrollArea, Sense, TextEdit, Ui, UiBuilder, WidgetInfo, WidgetType,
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
/// How far those of a look stand in from it.
const IN: f32 = 28.0;

/// The page of one sort of it.
pub(crate) struct Artworks {
    pub sort: Sort,
    form: FormState,
    /// The one that gets another name, and what had the keyboard when that began: its field.
    naming: Option<(users::Which, Option<Option<Id>>)>,
    used: Slot<u64, Arc<Used>>,
    /// What is typed to find one by its name.
    seek: String,
    /// The looks whose icons are shown.
    open: HashSet<users::Which>,
}

/// A line of a list.
enum Row<'a> {
    /// One of them; it is under the look that has it.
    One(&'a Own, bool),
    /// A look with so many icons of its own, under it where they are shown.
    Of(&'a Own, usize, bool),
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
            seek: String::new(),
            open: HashSet::new(),
        }
    }

    /// The lines for `all`, by their names, as far as they have what is typed in them. The icons that
    /// only one look has are one line, until they are asked for.
    fn rows<'a>(&self, all: &[&'a Own], used: Option<&'a Used>) -> Vec<Row<'a>> {
        let sought = self.seek.trim().to_lowercase();
        let has = |o: &Own| o.title.to_lowercase().contains(&sought);
        let look_of = |o: &Own| {
            let users = used.filter(|_| o.sort == Sort::Icon)?.get(&which(o))?;
            let only = users.things.is_empty() && users.files.is_empty();
            match &users.art[..] {
                [look] if only && look.sort == Sort::Look => Some(look),
                _ => None,
            }
        };
        let mut of_looks: HashMap<users::Which, Vec<&'a Own>> = HashMap::new();
        for own in all {
            if let Some(look) = look_of(own) {
                of_looks.entry(which(look)).or_default().push(own);
            }
        }
        of_looks.retain(|_, its| its.len() > 1);
        let mut out: Vec<(String, Vec<Row<'a>>)> = Vec::new();
        for own in all {
            let of = look_of(own).map(|look| (look, which(look)));
            let Some((look, its)) = of.and_then(|(look, w)| Some((look, of_looks.get_mut(&w)?)))
            else {
                if has(own) {
                    out.push((own.title.to_lowercase(), vec![Row::One(own, false)]));
                }
                continue;
            };
            // All of them come with the first.
            let mut its = std::mem::take(its);
            if !has(look) {
                its.retain(|o| has(o));
            }
            if its.is_empty() {
                continue;
            }
            let is_open = !sought.is_empty() || self.open.contains(&which(look));
            let mut rows = vec![Row::Of(look, its.len(), is_open)];
            if is_open {
                rows.extend(its.into_iter().map(|o| Row::One(o, true)));
            }
            out.push((look.title.to_lowercase(), rows));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.into_iter().flat_map(|(_, rows)| rows).collect()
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
        let seeks = TextEdit::singleline(&mut self.seek).hint_text("Search by name");
        let seeks = seeks.desired_width(260.0).margin(vec2(8.0, 5.0));
        ui.add(seeks.font(theme::text()));
        let lines = self.rows(&all, used.as_deref());
        if lines.is_empty() {
            return drop(draw::weak(ui, "No results"));
        }
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("artwork")
            .auto_shrink(false)
            .show_rows(ui, HIGH, lines.len(), |ui, rows| {
                for row in &lines[rows] {
                    match row {
                        Row::One(own, under) => {
                            let users = used.as_ref().and_then(|u| u.get(&which(own)));
                            self.line(ui, now, (own, *under), (users, is_known));
                        }
                        Row::Of(look, n, is_open) => self.of_look(ui, now, look, (*n, *is_open)),
                    }
                }
            });
    }

    /// The line of `look`, which has `n` icons of its own; whether they are shown under it.
    fn of_look(&mut self, ui: &mut Ui, now: &Now<'_>, look: &Own, (n, is_open): (usize, bool)) {
        let size = vec2(ui.available_width(), HIGH);
        let layout = Layout::right_to_left(Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.add_space(12.0);
            // What is found by typing is shown in any case.
            if self.seek.trim().is_empty() {
                let does = ["Show Icons", "Hide Icons"][usize::from(is_open)];
                if button(ui, true, does, look).clicked() && !self.open.remove(&which(look)) {
                    self.open.insert(which(look));
                }
            }
            let mut words = beside(ui, now, look, 0.0);
            if draw::link(&mut words, &look.title).clicked() {
                now.wish(Wish::Open(look_of(look)));
            }
            draw::weak(&mut words, count(n, "icon"));
        });
    }

    /// The line of `own`, in from the others if it is `under` a look, whose users are these; whether
    /// they are so now.
    fn line(
        &mut self,
        ui: &mut Ui,
        now: &Now<'_>,
        (own, under): (&Own, bool),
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
            let mut words = beside(ui, now, own, if under { IN } else { 0.0 });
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

/// The picture of `own`, so far from the left of what is left of its line, and the room for words
/// beside it.
fn beside(ui: &mut Ui, now: &Now<'_>, own: &Own, left: f32) -> Ui {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
    let from = pos2(rect.min.x + left, rect.min.y + 4.0);
    let at = Rect::from_min_size(from, vec2(SIDE, SIDE));
    pictured(ui, now, own, at);
    let words = rect
        .with_min_x(at.max.x + 10.0)
        .with_min_y(rect.min.y + 7.0);
    let layout = Layout::top_down(Align::Min);
    let mut words = ui.new_child(UiBuilder::new().max_rect(words).layout(layout));
    // Nothing of them gets under the buttons.
    let seen = words.clip_rect();
    words.set_clip_rect(seen.with_max_x(seen.max.x.min(rect.max.x)));
    words.spacing_mut().item_spacing.y = 2.0;
    words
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

/// What uses `own`, each to go to, as far as the line has room.
fn used_by(ui: &mut Ui, now: &Now<'_>, own: &Own, users: &Users) {
    let link = |ui: &mut Ui, words: &str| draw::link_within(ui, words, ui.available_width());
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
        } else if link(ui, &o.title).clicked() {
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
    if link(ui, &words).clicked() {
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
