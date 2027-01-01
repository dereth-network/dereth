//! The thing at the top of its form, as the game draws it: turned and brought nearer with the
//! pointer, and moved by the motions its body has.
//!
//! It stands still until something is asked of it. What it does once ends by itself; a stance, and
//! what it goes on doing, until it is stopped.

use egui::{
    vec2, Align2, Color32, Context, CornerRadius, CursorIcon, Frame, Margin, PointerButton, Rect,
    Sense, TextureHandle, TextureOptions, Ui, WidgetInfo, WidgetType,
};
use lyceum_annals::Val;
use lyceum_foundry::dresser::Missing;
use lyceum_looks::artist::{drag, Seen, View, ABOVE, FRONT, GROUND};
use lyceum_looks::{Ask, Body, MotionCommand, Stands};
use lyceum_widgets::theme::{self, Look, PAD};

use super::{hash, image, Shape, Shapes, MODEL};
use crate::draw;
use crate::files::{here, lack_borrowed, Said};
use crate::panel::{Now, Wish};
use crate::pick::{choices, Pick};
use crate::thing::{value, Thing};

/// How high the picture is, and how much of a low form it takes at most.
const HIGH: f32 = 220.0;
const PART: f32 = 0.4;
/// How much nearer a body comes for each point the wheel is.
const NEARER: f32 = 0.003;
/// How near it comes, and how far away it goes.
const NEAR: f32 = 4.0;
const FAR: f32 = 0.5;
/// The longest time that goes by for it from one frame to the next, in seconds.
const LONGEST: f64 = 0.1;

/// How long the body moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Moves {
    #[default]
    No,
    /// Until it has done what was asked of it.
    Once,
    /// Until it is stopped.
    On,
}

pub(super) struct Pane {
    /// What tells what it is about from others.
    about: Option<u64>,
    hidden: bool,
    heading: f32,
    pitch: f32,
    nearer: f32,
    moves: Moves,
    /// The time of day where it stands, and that of the window when it was last looked at moving.
    clock: f64,
    last: Option<f64>,
    ask: (u64, Ask),
    /// The first that was asked of this thing.
    since: u64,
    /// How the body stood when nothing was asked of it.
    rests: Option<Stands>,
    /// What this frame shows.
    view: Option<View>,
    seen: Option<Seen>,
    texture: Option<TextureHandle>,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            about: None,
            hidden: false,
            heading: FRONT,
            pitch: ABOVE,
            nearer: 1.0,
            moves: Moves::No,
            clock: 0.0,
            last: None,
            ask: (0, Ask::Rest),
            since: 0,
            rests: None,
            view: None,
            seen: None,
            texture: None,
        }
    }
}

impl Pane {
    /// What the frame shows, to be drawn when it is another than the last.
    pub fn wants(&self) -> Option<View> {
        self.view.clone()
    }

    /// Whether the body moves, and there is always another picture to come.
    pub fn moves(&self) -> bool {
        self.moves != Moves::No && self.view.is_some()
    }

    /// Nobody looks at it in this frame.
    pub fn is_away(&mut self) {
        (self.view, self.last) = (None, None);
    }

    /// Takes in what was drawn.
    pub fn takes(&mut self, ctx: &Context, mut seen: Seen) {
        if seen.view.ask.0 < self.since {
            return;
        }
        let done = seen.stands.is_none_or(|s| s.action.is_none());
        if seen.view.ask.0 == self.ask.0
            && (seen.refused || (done && self.moves == Moves::Once))
            && self.moves != Moves::No
        {
            self.moves = Moves::No;
        }
        if seen.view.ask.1 == Ask::Rest {
            self.rests = seen.stands;
        }
        // The body is built anew of other files, and goes on with what it did.
        let other = self.seen.as_ref().is_some_and(|s| s.files != seen.files);
        if other && self.moves == Moves::On {
            self.asks(self.ask.1.clone());
        }
        if let Some(p) = &mut seen.picture {
            let image = image(p);
            p.rgba = Vec::new();
            match &mut self.texture {
                Some(t) => t.set(image, TextureOptions::LINEAR),
                none => *none = Some(ctx.load_texture("look", image, TextureOptions::LINEAR)),
            }
        }
        self.seen = Some(seen);
    }

    /// Has the body do something.
    pub fn asks(&mut self, ask: Ask) {
        self.moves = match &ask {
            Ask::Rest => Moves::No,
            Ask::Do(all) if all.last().is_some_and(|m| m.is_action()) => Moves::Once,
            Ask::Do(_) => Moves::On,
        };
        self.ask = (self.ask.0 + 1, ask);
    }

    /// It is about something else from here on, when `about` is another.
    pub fn comes_to(&mut self, about: u64) {
        if self.about.replace(about) == Some(about) {
            return;
        }
        self.asks(Ask::Rest);
        *self = Self {
            about: self.about,
            hidden: self.hidden,
            clock: self.clock,
            since: self.ask.0,
            ask: self.ask.clone(),
            texture: self.texture.take(),
            ..Self::default()
        };
    }

    /// Draws it in `rect`, and turns it as the pointer says. Without a body it says that it
    /// is loaded, while the first files are opened (`opens`).
    pub fn draws(
        &mut self,
        ui: &Ui,
        rect: Rect,
        (body, opens): (Option<&Body>, bool),
        title: &str,
    ) {
        let round = CornerRadius::same(theme::ROUND);
        let [red, green, blue] = GROUND;
        ui.painter()
            .rect_filled(rect, round, Color32::from_rgb(red, green, blue));
        let id = ui.id().with("look");
        let r = ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
        r.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Image, true, format!("Picture of {title}"))
        });
        if r.dragged_by(PointerButton::Primary) {
            (self.heading, self.pitch) = drag((self.heading, self.pitch), r.drag_delta().into());
        }
        if r.contains_pointer() {
            let wheel = ui
                .input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta))
                .y;
            self.nearer = (self.nearer * (1.0 + wheel * NEARER)).clamp(FAR, NEAR);
        }
        if r.double_clicked() {
            (self.heading, self.pitch, self.nearer) = (FRONT, ABOVE, 1.0);
        }
        let time = ui.input(|i| i.time);
        match self.moves {
            Moves::No => self.last = None,
            _ => {
                let since = self.last.replace(time).map_or(0.0, |last| time - last);
                self.clock += since.clamp(0.0, LONGEST);
            }
        }
        let fine = ui.pixels_per_point();
        // LINT-OK: points of the screen.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let points = |v: f32| (v * fine).round().max(1.0) as u32;
        self.view = body.map(|body| View {
            body: body.clone(),
            heading: self.heading,
            pitch: self.pitch,
            nearer: self.nearer,
            size: [points(rect.width()), points(rect.height())],
            clock: self.clock,
            ask: self.ask.clone(),
        });
        if let Some(texture) = self.texture.as_ref().filter(|_| self.seen.is_some()) {
            egui::Image::new((texture.id(), rect.size()))
                .corner_radius(round)
                .paint_at(ui, rect);
        }
        if body.is_none() && opens {
            let (at, font) = (rect.center(), theme::text());
            let ink = Color32::from_gray(150);
            let words = "Loading…";
            ui.painter()
                .text(at, Align2::CENTER_CENTER, words, font, ink);
        }
        let how = "Drag to turn, scroll to zoom, double-click to reset";
        r.on_hover_cursor(CursorIcon::Grab).on_hover_text(how);
    }

    /// Whether the files `n` have no such model as `body` has.
    fn is_missing(&self, body: &Body, n: u32) -> bool {
        let seen = self.seen.as_ref();
        let seen = seen.filter(|s| s.files == n && s.view.body == *body);
        seen.is_some_and(|s| s.picture.is_none())
    }

    /// What can be asked of the body.
    fn does(&mut self, ui: &mut Ui, now: &Now<'_>) {
        if let Some(seen) = &self.seen {
            if seen.stances.len() > 1 && draw::link(ui, "Change Stance…").clicked() {
                let all = seen.stances.to_vec();
                let words = all.iter().map(|m| (word(now, *m), String::new()));
                now.wish(Wish::Pick(pick("Choose a stance", choices(words), all)));
            }
            let (lasting, once) = (&seen.choices.lasting, &seen.choices.once);
            let any = !(lasting.is_empty() && once.is_empty());
            if any && draw::link(ui, "Play Motion…").clicked() {
                let of = |all: &[MotionCommand], group: &'static str| {
                    let one = move |m: &MotionCommand| (*m, group);
                    all.iter().map(one).collect::<Vec<_>>()
                };
                let mut all = of(once, "Plays once");
                all.extend(of(lasting, "Repeats"));
                let words = all.iter().map(|(m, g)| (word(now, *m), (*g).to_owned()));
                let words = choices(words);
                let all = all.into_iter().map(|m| m.0).collect();
                now.wish(Wish::Pick(pick("Choose a motion", words, all)));
            }
            // Whatever it did once, it may stand as it did before.
            let rests = self.moves == Moves::No && seen.stands == self.rests;
            if !rests && draw::link(ui, "Stop").clicked() {
                now.wish(Wish::Moves(Ask::Rest));
            }
        }
        if draw::link(ui, "Hide Picture").clicked() {
            self.hidden = true;
        }
    }
}

fn pick(
    asks: &'static str,
    words: Vec<lyceum_widgets::palette::Command<'static>>,
    all: Vec<MotionCommand>,
) -> Pick {
    Pick {
        asks,
        all: words,
        then: Box::new(move |i| Wish::Moves(Ask::Do(vec![all[i]]))),
    }
}

/// What a person calls the motion or the stance `m`.
fn word(now: &Now<'_>, m: MotionCommand) -> String {
    let of = match m.is_style() {
        true => "MotionStance",
        false => "MotionCommand",
    };
    let known = now.schema().meaning.named(of);
    let known = known.filter(|e| e.name(m.0.into()).is_some());
    known.map_or_else(|| format!("0x{:08X}", m.0), |e| e.word(m.0.into()))
}

/// Shows `thing` as it looks, where it is of a kind that has a look: or why there is no picture, in
/// its place.
pub(crate) fn show(ui: &mut Ui, now: &Now<'_>, thing: &Thing) {
    if !now.has_shape(thing) {
        return;
    }
    let shapes = &mut *now.shapes.borrow_mut();
    let paged = shapes.is_on_page();
    if !paged {
        shapes.pane.comes_to(hash(&("thing", thing.item)));
    }
    // Its fields show it too, whether this picture is hidden or not. What has no model needs no
    // files to say so, and none are made for it.
    let model = value(&now.view(), &thing.state, MODEL).and_then(Val::int);
    shapes.bare = model.is_none_or(|m| m == 0);
    let shape = match shapes.bare {
        false => shapes.shape(now, thing),
        true => Err(bare(now, thing)),
    };
    shapes.lacks = match (&shape, model.is_some()) {
        (Ok(_), _) => false,
        (Err(_), true) => true,
        (Err(_), false) => !now.has_own_files(),
    };
    if paged {
        return;
    }
    let side = Margin {
        top: 0,
        bottom: 6,
        ..PAD.into()
    };
    let within = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
        if shapes.pane.hidden {
            shapes.pane.is_away();
            if draw::link(ui, "Show Picture").clicked() {
                shapes.pane.hidden = false;
                ui.ctx().request_repaint();
            }
            return;
        }
        let lacks = shape.as_ref().ok().and_then(|s| s.as_ref()?.lacks);
        match shape.and_then(|s| body(shapes, now, thing, s.as_deref())) {
            Err(said) => {
                shapes.pane.is_away();
                says(ui, now, &said);
            }
            Ok(body) => {
                let high = HIGH.min(ui.available_height() * PART);
                let size = vec2(ui.available_width(), high);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let opens = shapes.given.get().is_none();
                if let Some(why) = lacks {
                    draw::weak(ui, undressed(why));
                }
                (shapes.pane).draws(ui, rect, (body.as_ref(), opens), &thing.title);
                ui.horizontal_wrapped(|ui| shapes.pane.does(ui, now));
            }
        }
    };
    Frame::new().inner_margin(side).show(ui, within);
}

/// What is said of a creature that is drawn without what it wears.
fn undressed(why: Missing) -> &'static str {
    match why {
        Missing::NotThere => "Drawn without its clothes: Lyceum did not find Empyrean's tools.",
        Missing::Stopped => {
            "Drawn without its clothes: Empyrean's tools stopped. Start Lyceum again."
        }
    }
}

/// What is said of a `thing` without a model.
fn bare(now: &Now<'_>, thing: &Thing) -> Said {
    let kind = draw::kind_word(now.schema(), thing.kind).to_lowercase();
    Said {
        words: format!("This {kind} has no model"),
        act: None,
    }
}

/// The body of `thing`, which looks like `shape`: nothing while that is worked out; or why there is
/// none to be seen.
fn body(
    shapes: &Shapes,
    now: &Now<'_>,
    thing: &Thing,
    shape: Option<&Shape>,
) -> Result<Option<Body>, Said> {
    let said = |words: String| Said { words, act: None };
    let Some(shape) = shape else {
        return Ok(None);
    };
    let Some(body) = &shape.body else {
        return Err(bare(now, thing));
    };
    if shapes.pane.is_missing(body, shape.given.n) {
        // What was just added to the world is still to be laid over the files.
        let months = now.files.there();
        let key = months
            .as_ref()
            .map(|m| (here(m, now.at), now.files.lay(now)));
        if !key.is_some_and(|k| shapes.given.has(&k)) {
            return Ok(None);
        }
        let month = now.month(now.at);
        // It may be one of those that are still to be downloaded.
        if let Some(said) = months.and_then(|m| lack_borrowed(&m, now.at, month)) {
            return Err(said);
        }
        return Err(said(format!("The model isn't in {month}'s DAT files")));
    }
    let artist = shapes.artist.as_ref();
    if let Some(why) = artist.and_then(|a| a.problem(&shape.given.drawn(), body)) {
        return Err(said(format!("Couldn't draw the picture: {why}")));
    }
    Ok(Some(body.clone()))
}

/// Says it where the picture would be, with what can be done about it.
fn says(ui: &mut Ui, now: &Now<'_>, said: &Said) {
    let look = Look::of(ui);
    let ground = Frame::new()
        .fill(look.paper)
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(PAD);
    ground.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            draw::weak(ui, said.words.as_str());
            if let Some(act) = said.act {
                if draw::link(ui, act.words()).clicked() {
                    act.does(now, now.at);
                }
            }
        });
    });
}
