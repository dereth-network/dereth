//! The editor's menus: lines close together and as wide as the menu, so that the pointer is
//! always on one of them.
//!
//! A line is one of egui's buttons ([`Ui::button`], with [`egui::Button::shortcut_text`] for its
//! keys), a [`tick`](crate::tick::tick), or a [`submenu`]. A press closes the menu, but for one
//! on a box to tick: there may be another to tick.
//!
//! | Keys | What they do |
//! |---|---|
//! | Shift+F10, the menu key | the menu of what the cursor is on opens beside it, its first line chosen |
//! | Down, Up, Home, End | through the lines of an open menu, whoever opened it |
//! | Enter, Space | the chosen line is done, and the menu closes |
//! | Escape | the menu closes |
//!
//! Whoever had the keyboard has it again after that. The menu key is Shift+F10 to a program: the
//! window makes one of the other.
//!
//! ```
//! # let ctx = egui::Context::default();
//! # lyceum_widgets::theme::put_on(&ctx);
//! use lyceum_widgets::menu;
//!
//! # let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
//! # let row = ui.label("Marsh Boar");
//! menu::on(&row, |ui| {
//!     if ui.button("Take out here").clicked() {
//!         println!("the boar is gone");
//!     }
//! });
//! # }).drop_without_applying_deltas();
//! ```

use egui::containers::menu::{menu_style, MenuConfig, SubMenuButton};
use egui::{
    pos2, vec2, Atom, Button, Context, EventFilter, Id, Key, Modifiers, Popup, PopupCloseBehavior,
    Pos2, Rect, Response, SetOpenCommand, Style, TextWrapMode, Ui, UiKind, UiStackInfo, WidgetRect,
};

use crate::icon::Icon;
use crate::strokes;
use crate::theme::{PAD, ROW};

/// How large the arrow at the end of a line is.
const ARROW: f32 = 12.0;

/// The menu that the right button opens on `thing`, where the pointer is, and the keys where its
/// cursor is while it has the keyboard. While it is open, what `lines` answers.
pub fn on<R>(thing: &Response, lines: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    on_with(thing, thing.has_focus(), lines)
}

/// The same for a `thing` that never has the keyboard itself: the keys open its menu when they are
/// for it by what the program knows (`keys`).
pub fn on_with<R>(thing: &Response, keys: bool, lines: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let (ctx, id) = (&thing.ctx, Popup::default_response_id(thing));
    let mut menu = Popup::context_menu(thing);
    if thing.secondary_clicked() {
        Led::over(ctx, id);
    }
    let ask = |i: &mut egui::InputState| i.consume_key(Modifiers::SHIFT, Key::F10);
    if keys && !Popup::is_any_open(ctx) && ctx.input_mut(ask) {
        let place = ctx.data(|d| d.get_temp::<Rect>(thing.id.with(PLACE)));
        // The cursor may be out of sight.
        let place = place.map_or(thing.rect, |p| p.intersect(thing.rect));
        let at = place.left_bottom() + vec2(PAD, 0.0);
        Led::begin(ctx, id, Some(thing.rect.clamp(at)));
        menu = menu.open_memory(SetOpenCommand::Bool(true));
    }
    if let Some(at) = Led::of(ctx, id).and_then(|l| l.at) {
        menu = menu.at_position(at);
    }
    show(menu, lines)
}

/// Where what the cursor of a widget is on was drawn, by the widget.
const PLACE: &str = "the menu's place";

/// Says that the cursor of the widget `of` is on something at `place`: its menu opens there.
pub fn stands_at(ctx: &Context, of: Id, place: Rect) {
    ctx.data_mut(|d| d.insert_temp(of.with(PLACE), place));
}

/// A menu that a person goes through with the keys.
#[derive(Clone, Copy, Debug)]
struct Led {
    menu: Id,
    /// Where it is, when the keys opened it.
    at: Option<Pos2>,
    /// Who has the keyboard again when it is closed.
    back: Option<Id>,
    /// One of its lines had the keyboard already.
    begun: bool,
}

impl Led {
    const KEPT: &'static str = "a menu that is gone through with the keys";

    fn of(ctx: &Context, menu: Id) -> Option<Self> {
        let led = ctx.data(|d| d.get_temp::<Self>(Id::new(Self::KEPT)));
        led.filter(|l| l.menu == menu)
    }

    fn keep(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Id::new(Self::KEPT), self));
    }

    fn begin(ctx: &Context, menu: Id, at: Option<Pos2>) -> Self {
        let back = ctx.memory(|m| m.focused());
        let led = Self {
            menu,
            at,
            back,
            begun: false,
        };
        led.keep(ctx);
        led
    }

    fn over(ctx: &Context, menu: Id) {
        if Self::of(ctx, menu).is_some() {
            ctx.data_mut(|d| d.remove::<Self>(Id::new(Self::KEPT)));
        }
    }
}

/// Goes through the lines of `menu`, which `ui` has just drawn, as the keys ask. Answers them, and
/// whether one was done.
fn go_through(ui: &Ui, menu: Id) -> (Vec<Id>, bool) {
    let ctx = ui.ctx();
    let lines: Vec<Id> = ctx.viewport(|v| {
        // Egui has the menu as a whole pressed as well: under this name.
        let menu = ui.layer_id().id.with("move");
        let is_line = |w: &&WidgetRect| w.enabled && w.sense.is_focusable() && w.id != menu;
        let all = v.this_pass.widgets.get_layer(ui.layer_id());
        all.filter(is_line).map(|w| w.id).collect()
    });
    strokes::one(ctx);
    let (led, has) = (Led::of(ctx, menu), ctx.memory(|m| m.focused()));
    let begins = led.is_some_and(|l| !l.begun);
    if ui.is_sizing_pass() || lines.is_empty() {
        // It is only measured yet: what is typed waits for its lines.
        if begins {
            strokes::hold(ctx);
            ctx.request_repaint();
        }
        return (lines, false);
    }
    let on = has.and_then(|h| lines.iter().position(|l| *l == h));
    let last = lines.len() - 1;
    let to = ui.input_mut(|i| {
        let mut asks = |key| i.consume_key(Modifiers::NONE, key);
        if asks(Key::ArrowDown) {
            Some(on.map_or(0, |n| if n == last { 0 } else { n + 1 }))
        } else if asks(Key::ArrowUp) {
            Some(on.and_then(|n| n.checked_sub(1)).unwrap_or(last))
        } else if asks(Key::Home) {
            Some(0)
        } else if asks(Key::End) {
            Some(last)
        } else {
            None
        }
    });
    if let Some(to) = to.or(begins.then_some(0)) {
        let led = led.unwrap_or_else(|| Led::begin(ctx, menu, None));
        Led { begun: true, ..led }.keep(ctx);
        ctx.memory_mut(|m| m.request_focus(lines[to]));
        // The arrows are the menu's own from the line's next frame on.
        strokes::hold(ctx);
        ctx.request_repaint();
        return (lines, false);
    }
    let Some(line) = on.map(|n| lines[n]) else {
        return (lines, false);
    };
    let arrows = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ctx.memory_mut(|m| m.set_focus_lock_filter(line, arrows));
    let done = ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    (lines, done)
}

/// The menu that a press on `button` opens below it. While it is open, what `lines` answers.
pub fn under<R>(button: &Response, lines: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    show(Popup::menu(button).gap(3.0), lines)
}

/// The same, which the keys open too, when they are for `button` by what the program knows
/// (`keys`): its first line is chosen then.
pub(crate) fn under_with<R>(
    button: &Response,
    keys: bool,
    lines: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let mut menu = Popup::menu(button).gap(3.0);
    if keys {
        Led::begin(&button.ctx, Popup::default_response_id(button), None);
        menu = menu.open_memory(SetOpenCommand::Bool(true));
    }
    show(menu, lines)
}

/// Whether the menu [under](under) the button `button` is open.
pub(crate) fn is_under(ctx: &Context, button: Id) -> bool {
    Popup::is_id_open(ctx, button.with("popup"))
}

/// Shows one of egui's menus as one of the editor's.
pub(crate) fn show<R>(menu: Popup<'_>, lines: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let (ctx, id) = (menu.ctx().clone(), menu.get_id());
    let closing = closing(&ctx);
    // The menus that open from this one look here for what they are like.
    let passed_on = MenuConfig::new().style(dense).close_behavior(closing);
    let info =
        UiStackInfo::new(UiKind::Menu).with_tag_value(MenuConfig::MENU_CONFIG_TAG, passed_on);
    let menu = menu.style(dense).close_behavior(closing).info(info);
    let shown = menu.show(|ui| {
        let answer = lines(ui);
        (answer, go_through(ui, id))
    });
    let (answer, (lines, done)) = match shown {
        Some(s) => (Some(s.inner.0), s.inner.1),
        None => (None, (Vec::new(), false)),
    };
    if done && closing == PopupCloseBehavior::CloseOnClick {
        Popup::close_id(&ctx, id);
    }
    if let Some(led) = Led::of(&ctx, id).filter(|_| !Popup::is_id_open(&ctx, id)) {
        Led::over(&ctx, id);
        // Unless a press gave it to something else.
        let has = ctx.memory(|m| m.focused());
        if let Some(back) = led.back.filter(|_| has.is_none_or(|h| lines.contains(&h))) {
            ctx.memory_mut(|m| m.request_focus(back));
            strokes::hold(&ctx);
            ctx.request_repaint();
        }
    }
    answer
}

/// Where a box to tick leaves word that the pointer is on it.
const ON_A_BOX: &str = "the pointer is on a box in a menu";

/// The pointer or the keyboard is on a box to tick in a menu, or on what opens another menu.
pub(crate) fn on_a_box(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(Id::new(ON_A_BOX), pass));
}

/// Which presses close a menu in this frame.
fn closing(ctx: &Context) -> PopupCloseBehavior {
    let last = ctx.cumulative_pass_nr().wrapping_sub(1);
    if ctx.data(|d| d.get_temp(Id::new(ON_A_BOX))) == Some(last) {
        PopupCloseBehavior::CloseOnClickOutside
    } else {
        PopupCloseBehavior::CloseOnClick
    }
}

fn dense(style: &mut Style) {
    menu_style(style);
    // A line that comes while the menu is open makes it wider, not itself two.
    style.wrap_mode = Some(TextWrapMode::Extend);
    let s = &mut style.spacing;
    s.item_spacing.y = 0.0;
    s.button_padding = vec2(PAD, 2.0);
    s.interact_size.y = ROW + 2.0;
}

/// Adds a line to a menu that opens a menu of its own, with the lines that `lines` adds. Egui's
/// [`Ui::menu_button`] does the same with an arrow that the editor's fonts don't have.
pub fn submenu(ui: &mut Ui, words: &str, lines: impl FnOnce(&mut Ui)) -> Response {
    let room = Atom::custom(Id::new("arrow"), [ARROW, 1.0]);
    let button = Button::new(words).right_text(room);
    let (response, _) = SubMenuButton::from_button(button).ui(ui, lines);
    if response.has_focus() {
        on_a_box(ui.ctx());
    }
    let r = response.rect;
    let x = r.max.x - ui.spacing().button_padding.x - ARROW / 2.0;
    let color = ui.style().interact(&response).text_color();
    Icon::Right.paint(ui.painter(), pos2(x, r.center().y), ARROW, color);
    response
}
