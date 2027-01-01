//! The look: every color, size and typeface of the editor, light and dark, in this one file.
//!
//! [`put_on`] dresses an egui context once, at the start; whether it is light or dark follows
//! egui's own setting ([`egui::Context::set_theme`]). A widget asks [`Look::of`] for its colors and
//! the functions below for its type, so nothing else names a color or a size.
//!
//! Emphasis comes from weight and from one accent color. The four marks a world's rows carry
//! ([`Mark`]) each have a color, a shape and a word: the colors stay apart for people who see
//! fewer of them, and the shape says the same without any.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::style::{ScrollAnimation, ScrollStyle, Selection, WidgetVisuals, Widgets};
use egui::{
    vec2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Shadow, Stroke, Style, SurrenderFocusOn, TextStyle, Theme, Ui, Visuals,
};

use crate::press::Second;
use crate::scroll::BAR;
use crate::strokes::Strokes;

/// The height of a row of a table, a list and a form.
pub const ROW: f32 = 22.0;
/// The room left and right of a text in a cell.
pub const PAD: f32 = 7.0;
/// How round a corner is: a button, a field, a chip.
pub const ROUND: u8 = 4;
/// The size of the text that is read and typed.
pub const TEXT: f32 = 13.0;
/// The size of the text beside it: a chip, a note, a second line.
pub const SMALL: f32 = 11.5;
/// The size of a panel's title.
pub const TITLE: f32 = 15.0;

/// What a row, a field or a chip says about itself in the month being worked in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// It exists from this month on.
    New,
    /// It is older, and different from this month on.
    Changed,
    /// It ends with this month.
    Gone,
    /// A later month brings it.
    Later,
    /// It can't go on without the person.
    Ask,
}

impl Mark {
    /// Every mark, in the order they are explained in.
    pub const ALL: [Mark; 5] = [Mark::New, Mark::Changed, Mark::Gone, Mark::Later, Mark::Ask];

    /// The mark in words, as a chip says it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Mark::New => "Added this month",
            Mark::Changed => "Changed this month",
            Mark::Gone => "Removed this month",
            Mark::Later => "Added later",
            Mark::Ask => "Needs attention",
        }
    }

    /// The mark in a word or two, for the narrow room beside a value.
    #[must_use]
    pub fn brief(self) -> &'static str {
        match self {
            Mark::New => "Added",
            Mark::Changed => "Changed",
            Mark::Gone => "Removed",
            Mark::Later | Mark::Ask => self.words(),
        }
    }
}

/// The colors of one meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tone {
    /// Its text and its shape.
    pub ink: Color32,
    /// The ground of a chip or a whole row, light enough for ordinary text.
    pub wash: Color32,
}

/// The colors of the editor, light or dark.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Behind and between the panes.
    pub page: Color32,
    /// A pane's ground.
    pub panel: Color32,
    /// Where content is: a table, a list, a field.
    pub paper: Color32,
    /// The ground of a table's column titles.
    pub header: Color32,
    /// The thin lines between rows.
    pub line: Color32,
    /// The line around a field, a button, a pane.
    pub edge: Color32,
    /// Text that is read.
    pub text: Color32,
    /// Text beside it: a unit, a note, a column's title.
    pub weak: Color32,
    /// Text that is only a hint, and what can't be used now.
    pub faint: Color32,
    /// Where the keyboard is, what is chosen, what a press does first.
    pub accent: Color32,
    /// Text on a ground of the accent color.
    pub on_accent: Color32,
    /// The ground of what is chosen.
    pub select: Color32,
    /// The ground of the row or the control under the pointer.
    pub hover: Color32,
    /// A button's ground.
    pub button: Color32,
    /// New here.
    pub new: Tone,
    /// Changed here.
    pub changed: Tone,
    /// Taken out here.
    pub gone: Tone,
    /// Comes later.
    pub later: Tone,
    /// Needs an answer, and what is wrong with a value: the one warning color there is.
    pub ask: Tone,
}

const fn hex(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const fn tone(ink: u32, wash: u32) -> Tone {
    Tone {
        ink: hex(ink),
        wash: hex(wash),
    }
}

/// The light look.
pub const LIGHT: Look = Look {
    page: hex(0xE6E9ED),
    panel: hex(0xF6F7F8),
    paper: hex(0xFFFFFF),
    header: hex(0xEEF0F3),
    line: hex(0xE6E9EC),
    edge: hex(0xC6CCD4),
    text: hex(0x1C2127),
    weak: Color32::from_rgb(0x59, 0x62, 0x6E),
    faint: hex(0x8B94A0),
    accent: hex(0x1D5FBF),
    on_accent: hex(0xFFFFFF),
    select: hex(0xD3E3FA),
    hover: hex(0xF0F4FA),
    button: hex(0xFFFFFF),
    new: tone(0x08766E, 0xDCF2EF),
    changed: tone(0x8C5200, 0xFBEED6),
    gone: tone(0x78123F, 0xF8E6EC),
    later: tone(0x4F38A0, 0xEBE8F8),
    ask: tone(0xB5330B, 0xFFE7DC),
};

/// The dark look.
pub const DARK: Look = Look {
    page: hex(0x101214),
    panel: hex(0x1D2024),
    paper: hex(0x181B1F),
    header: hex(0x24282D),
    line: hex(0x262A30),
    edge: hex(0x3C434C),
    text: hex(0xDCE0E5),
    weak: hex(0xA2ABB7),
    faint: Color32::from_rgb(0x6C, 0x76, 0x83),
    accent: Color32::from_rgb(0x74, 0xAD, 0xF9),
    on_accent: hex(0x0F1B2B),
    select: hex(0x213B62),
    hover: hex(0x21262D),
    button: hex(0x2A2F36),
    new: tone(0x78E2D5, 0x143533),
    changed: tone(0xF0BC5E, 0x382C14),
    gone: tone(0xEA7E93, 0x3A1E27),
    later: tone(0xA09DF6, 0x292747),
    ask: tone(0xFF9468, 0x432314),
};

impl Look {
    /// The look `ui` is drawn in.
    #[must_use]
    pub fn of(ui: &Ui) -> &'static Look {
        Self::when(ui.visuals().dark_mode)
    }

    /// The dark look, or the light one.
    #[must_use]
    pub fn when(dark: bool) -> &'static Look {
        if dark {
            &DARK
        } else {
            &LIGHT
        }
    }

    /// The colors of a mark.
    #[must_use]
    pub fn tone(&self, mark: Mark) -> Tone {
        match mark {
            Mark::New => self.new,
            Mark::Changed => self.changed,
            Mark::Gone => self.gone,
            Mark::Later => self.later,
            Mark::Ask => self.ask,
        }
    }
}

/// The type of ordinary text.
#[must_use]
pub fn text() -> FontId {
    FontId::new(TEXT, FontFamily::Proportional)
}

/// The type of a word that stands out.
#[must_use]
pub fn bold() -> FontId {
    FontId::new(TEXT, bold_family())
}

/// The type of a note, a chip, a second line.
#[must_use]
pub fn small() -> FontId {
    FontId::new(SMALL, FontFamily::Proportional)
}

/// The type of a note's emphasis.
#[must_use]
pub fn small_bold() -> FontId {
    FontId::new(SMALL, bold_family())
}

/// The type of a panel's title.
#[must_use]
pub fn title() -> FontId {
    FontId::new(TITLE, bold_family())
}

/// The type of text whose letters stand in columns: a script, a value in hex.
#[must_use]
pub fn mono() -> FontId {
    FontId::new(TEXT, FontFamily::Monospace)
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Dresses `ctx`: its typefaces, egui's own widgets in the light and the dark look, and what a
/// press and a turn of the wheel do.
pub fn put_on(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_style_of(Theme::Light, style(&LIGHT, false));
    ctx.set_style_of(Theme::Dark, style(&DARK, true));
    ctx.options_mut(|o| {
        // Three rows to a notch.
        o.input_options.line_scroll_speed = 3.0 * ROW;
        // What was typed is taken when a button goes down, before what it does when it goes up.
        o.input_options.surrender_focus_on = SurrenderFocusOn::Presses;
    });
    ctx.add_plugin(Strokes::default());
    ctx.add_plugin(Second::default());
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let faces: [(&str, &'static [u8]); 3] = [
        (
            "Liberation Sans",
            include_bytes!("../fonts/LiberationSans-Regular.ttf"),
        ),
        (
            "Liberation Sans Bold",
            include_bytes!(
                "../../../../dereth/client/crates/classic-fonts/fonts/LiberationSans-Bold.ttf"
            ),
        ),
        (
            "Liberation Mono",
            include_bytes!("../fonts/LiberationMono-Regular.ttf"),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    for (family, face) in [
        (FontFamily::Proportional, "Liberation Sans"),
        (bold_family(), "Liberation Sans Bold"),
        (FontFamily::Monospace, "Liberation Mono"),
    ] {
        fonts.families.insert(family, vec![face.to_owned()]);
    }
    fonts
}

fn style(look: &Look, dark: bool) -> Style {
    let mut style = Style {
        text_styles: BTreeMap::from([
            (TextStyle::Small, small()),
            (TextStyle::Body, text()),
            (TextStyle::Button, text()),
            (TextStyle::Heading, title()),
            (TextStyle::Monospace, mono()),
        ]),
        drag_value_text_style: TextStyle::Body,
        visuals: visuals(look, dark),
        // A state shows at once: a fade is a dozen frames run for nothing.
        animation_time: 0.0,
        scroll_animation: ScrollAnimation::none(),
        ..Style::default()
    };
    let s = &mut style.spacing;
    s.item_spacing = vec2(8.0, 6.0);
    s.button_padding = vec2(10.0, 3.0);
    s.interact_size = vec2(24.0, 24.0);
    s.window_margin = Margin::same(12);
    s.menu_margin = Margin::same(5);
    s.menu_spacing = 2.0;
    s.menu_width = 280.0;
    s.tooltip_width = 360.0;
    s.combo_height = 320.0;
    // The bars look like those of the tables and lists: a handle beside the content, without a
    // ground. Its colors are parts of the text's, the way egui has them for bars that float.
    let (rest, held) = if dark { (0.16, 0.41) } else { (0.22, 0.49) };
    s.scroll = ScrollStyle {
        floating: true,
        floating_width: 7.0,
        floating_allocated_width: BAR,
        bar_width: 7.0,
        bar_inner_margin: 3.0,
        bar_outer_margin: 2.0,
        handle_min_length: 30.0,
        foreground_color: true,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: rest,
        active_handle_opacity: rest,
        interact_handle_opacity: held,
        ..ScrollStyle::solid()
    };
    let i = &mut style.interaction;
    i.selectable_labels = false;
    i.tooltip_delay = 0.35;
    style
}

fn visuals(look: &Look, dark: bool) -> Visuals {
    let base = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let corner = CornerRadius::same(ROUND);
    let widget = |fill, edge, ink| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, edge),
        corner_radius: corner,
        fg_stroke: Stroke::new(1.0, ink),
        expansion: 0.0,
    };
    let shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 38 }),
    };
    let mut visuals = Visuals {
        weak_text_color: Some(look.weak),
        widgets: Widgets {
            noninteractive: widget(look.panel, look.edge, look.text),
            inactive: widget(look.button, look.edge, look.text),
            hovered: widget(look.hover, look.accent, look.text),
            active: widget(look.select, look.accent, look.text),
            open: widget(look.select, look.accent, look.text),
        },
        selection: Selection {
            bg_fill: look.select,
            stroke: Stroke::new(1.5, look.accent),
        },
        hyperlink_color: look.accent,
        faint_bg_color: look.header,
        extreme_bg_color: look.paper,
        text_edit_bg_color: Some(look.paper),
        code_bg_color: look.header,
        warn_fg_color: look.ask.ink,
        error_fg_color: look.ask.ink,
        window_corner_radius: CornerRadius::same(ROUND + 2),
        window_shadow: shadow,
        window_fill: look.panel,
        window_stroke: Stroke::new(1.0, look.edge),
        window_highlight_topmost: false,
        menu_corner_radius: CornerRadius::same(ROUND + 2),
        panel_fill: look.panel,
        popup_shadow: shadow,
        collapsing_header_frame: false,
        indent_has_left_vline: false,
        ..base
    };
    visuals.text_cursor.stroke = Stroke::new(1.5, look.accent);
    // A cursor that blinks is two frames a second for as long as a field is open.
    visuals.text_cursor.blink = false;
    visuals
}
