//! The fixed panels: the vitals across the top, the chat and the toolbar across the bottom, one
//! panel at a time down the right side, and the view of the world in what is left between them.
//!
//! They are the same windows the floating interface has, read from the same files and arranged by
//! the table in `rows`: [`arrange`] is given every layout as it is loaded and moves what the table
//! names. The frames take the floating windows' own ids, so the game screen binds them as it
//! binds those; what a fixed frame does differently is [`FixedPanels`].

use std::collections::BTreeMap;

use dereth_client_contract::options::interface::Interface;
use dereth_primitives::DataId;
use dereth_ui::desc::{incorporation, ElementDesc, LayoutDesc, MediaDesc, MediaFields, StateDesc};
use dereth_ui::layout::{EdgeMode, Edges};
use dereth_ui::props::PropertyValue;
use dereth_ui::{Box2D, ElemHandle, ElementId, ElementType, StateId, UiSystem};

use crate::screens::gameplay::window;

mod colors;
mod rows;

pub use colors::recolor;

/// The bar across the top: the vitals and the indicators. Only the fixed panels have it.
pub const TOP_BAR: ElementId = ElementId(0x1000_0496);
/// The radar at the head of the side panel.
pub const SIDE_RADAR: ElementId = ElementId(0x1000_003D);
/// What holds the side panel's pages.
const PAGES: ElementId = ElementId(0x1000_0180);
/// How far down the side panel its pages start: the height of the radar over them.
const RADAR_HEIGHT: i32 = 120;
/// The least and the greatest height of the chat, between which the camera moves back.
const LOW_CHAT: i32 = 100;
const HIGH_CHAT: i32 = 360;

/// An element's hide attribute.
const HIDE: u32 = 0x3B;
/// The panel id a page of a panel stack carries.
const PANEL_ID: u32 = 0x1000_0029;

/// A window the table adds.
struct Child {
    id: u32,
    base: Option<(u32, u32)>,
    place: [i32; 4],
    edges: [EdgeMode; 4],
    picture: Option<u32>,
    panel: Option<u32>,
}

/// One of the frames, built from a window another layout holds.
const fn frame(id: ElementId, base: (u32, u32), place: [i32; 4], edges: [EdgeMode; 4]) -> Child {
    Child {
        id: id.0,
        base: Some(base),
        place,
        edges,
        picture: None,
        panel: None,
    }
}

/// A page of the side panel, shown and hidden under a panel id.
const fn page(
    id: ElementId,
    base: (u32, u32),
    place: [i32; 4],
    edges: [EdgeMode; 4],
    panel: u32,
) -> Child {
    let mut c = frame(id, base, place, edges);
    c.panel = Some(panel);
    c
}

/// A window that is only a picture.
const fn plain(id: u32, place: [i32; 4], edges: [EdgeMode; 4], picture: u32) -> Child {
    Child {
        id,
        base: None,
        place,
        edges,
        picture: Some(picture),
        panel: None,
    }
}

/// What a row does to its window.
enum Change {
    /// Stand it at x, y in its parent, this wide and high.
    Place(i32, i32, i32, i32),
    /// Make it this wide and high; whoever uses it says where it stands.
    Size(i32, i32),
    /// Tie its left, top, right and bottom to its parent's.
    Edges(EdgeMode, EdgeMode, EdgeMode, EdgeMode),
    /// Draw it with this picture.
    Picture(u32),
    /// Draw it with this picture in one of its states.
    StatePicture(u32, u32),
    /// Draw no picture of its own.
    NoPicture,
    /// Build it from another window.
    Base(u32, u32),
    /// Give one of its properties a number.
    Set(u32, i32),
    /// Take away one of its properties.
    Forget(u32),
    /// Start it hidden.
    Hide,
    /// Start it shown.
    Show,
    /// Leave it out.
    Drop,
    /// Call it by another id.
    Rename(ElementId),
    /// Put a window inside it.
    Add(Child),
}

/// A change to the window reached by going down these ids from the top of its layout.
struct Row {
    path: &'static [u32],
    change: Change,
}

const fn row(path: &'static [u32], change: Change) -> Row {
    Row { path, change }
}

/// Arrange one layout as the fixed panels have it. A layout the table does not name is left as it
/// is, and so is a window a layout does not hold.
pub fn arrange(layout: &mut LayoutDesc) {
    for (did, rows) in rows::ROWS {
        if DataId(*did) == layout.did {
            for r in *rows {
                apply(&mut layout.elements, r.path, &r.change);
            }
        }
    }
}

fn apply(windows: &mut BTreeMap<ElementId, ElementDesc>, path: &[u32], what: &Change) {
    match (path, what) {
        ([], _) => {}
        ([up, id], Change::Drop | Change::Rename(_)) => {
            let id = ElementId(*id);
            let Some(p) = windows.get_mut(&ElementId(*up)) else {
                return;
            };
            let Some(mut d) = p.children.remove(&id) else {
                return;
            };
            let at = p.child_chain.iter().position(|c| *c == id);
            if let Change::Rename(new) = what {
                d.element_id = *new;
                p.children.insert(*new, d);
                if let Some(i) = at {
                    p.child_chain[i] = *new;
                }
            } else if let Some(i) = at {
                p.child_chain.remove(i);
            }
        }
        ([id], _) => {
            if let Some(d) = windows.get_mut(&ElementId(*id)) {
                change(d, what);
            }
        }
        ([up, rest @ ..], _) => {
            if let Some(d) = windows.get_mut(&ElementId(*up)) {
                apply(&mut d.children, rest, what);
            }
        }
    }
}

fn change(d: &mut ElementDesc, c: &Change) {
    match c {
        Change::Place(x, y, w, h) => place(&mut d.base, [*x, *y, *w, *h]),
        Change::Size(w, h) => {
            d.base.width = *w;
            d.base.height = *h;
            d.base.incorporation |= incorporation::WIDTH | incorporation::HEIGHT;
        }
        Change::Edges(left, top, right, bottom) => {
            d.edges = Edges {
                left: *left,
                top: *top,
                right: *right,
                bottom: *bottom,
            };
        }
        Change::Picture(id) => picture(&mut d.base, *id),
        Change::StatePicture(state, id) => {
            if let Some(s) = d.states.get_mut(&StateId(*state)) {
                picture(s, *id);
            }
        }
        Change::NoPicture => d
            .base
            .media
            .retain(|m| !matches!(m.fields, MediaFields::Image { .. })),
        Change::Base(layout, element) => {
            d.base_layout = DataId(*layout);
            d.base_element = ElementId(*element);
        }
        Change::Set(id, v) => d.base.properties.set(*id, PropertyValue::Integer(*v)),
        Change::Forget(id) => {
            d.base.properties.remove(*id);
        }
        Change::Hide => d.base.properties.set(HIDE, PropertyValue::Bool(true)),
        Change::Show => d.base.properties.set(HIDE, PropertyValue::Bool(false)),
        Change::Add(c) => add(d, c),
        // Done where the parent is at hand.
        Change::Drop | Change::Rename(_) => {}
    }
}

fn place(s: &mut StateDesc, [x, y, w, h]: [i32; 4]) {
    (s.x, s.y, s.width, s.height) = (x, y, w, h);
    s.incorporation |=
        incorporation::X | incorporation::Y | incorporation::WIDTH | incorporation::HEIGHT;
}

/// Put `id` where the state's own picture is, or give it one.
fn picture(s: &mut StateDesc, id: u32) {
    for m in &mut s.media {
        if let MediaFields::Image { file, .. } = &mut m.fields {
            *file = DataId(id);
            return;
        }
    }
    s.media.push(MediaDesc {
        media_type: 5,
        type_echo_ok: true,
        fields: MediaFields::Image {
            file: DataId(id),
            draw_mode: 1,
        },
    });
}

fn add(parent: &mut ElementDesc, c: &Child) {
    let [left, top, right, bottom] = c.edges;
    let mut d = ElementDesc {
        element_id: ElementId(c.id),
        // A window built from another takes that one's type; a picture is a plain element.
        ty: ElementType(if c.base.is_some() { 0 } else { 3 }),
        edges: Edges {
            left,
            top,
            right,
            bottom,
        },
        read_order: parent
            .children
            .values()
            .map(|c| c.read_order + 1)
            .max()
            .unwrap_or(0),
        ..ElementDesc::default()
    };
    if let Some((layout, element)) = c.base {
        d.base_layout = DataId(layout);
        d.base_element = ElementId(element);
    }
    place(&mut d.base, c.place);
    if let Some(p) = c.picture {
        picture(&mut d.base, p);
    }
    if let Some(p) = c.panel {
        d.base.properties.set(PANEL_ID, PropertyValue::Enum(p));
    }
    parent.children.insert(d.element_id, d);
    parent.child_chain.push(ElementId(c.id));
}

/// The frames of a game screen arranged as fixed panels.
#[derive(Debug, Clone, Copy)]
pub struct FixedPanels {
    pub top: ElemHandle,
    /// The side panel, shown while one of its pages is open.
    pub side: ElemHandle,
    pub pages: Option<ElemHandle>,
    pub chat: ElemHandle,
    /// The panel on top of the chat: combat, trade and the rest.
    pub lower: ElemHandle,
    pub view: ElemHandle,
    /// The radar over the view, shown while the side panel and its own radar are away.
    pub radar: Option<ElemHandle>,
}

impl FixedPanels {
    /// The frames under `root`, when it is arranged as fixed panels.
    #[must_use]
    pub fn find(ui: &UiSystem, root: ElemHandle) -> Option<Self> {
        let find = |id| ui.get_child_recursive(root, id);
        let side = find(window::PANEL_STACK)?;
        Some(Self {
            top: find(TOP_BAR)?,
            side,
            pages: ui.get_child_recursive(side, PAGES),
            chat: find(window::MAIN_CHAT)?,
            lower: find(window::ENV_PANEL)?,
            view: find(window::SMART_BOX)?,
            radar: find(window::RADAR),
        })
    }

    /// Whether the side panel is open.
    #[must_use]
    pub fn side_open(&self, ui: &UiSystem) -> bool {
        shown(ui, self.side)
    }

    /// How far back the camera stands for the view these frames leave: [`camera_distance`].
    #[must_use]
    pub fn camera_distance(&self, ui: &UiSystem) -> f32 {
        camera_distance(self.side_open(ui), box_of(ui, self.chat).height())
    }

    /// Fit the frames to each other: the lower panel stands on the chat and is as wide as the
    /// view, and the view fills what the shown frames leave. Run every frame, so a chat dragged
    /// taller, a panel opened or a window resized is followed at once.
    pub fn fit(&self, ui: &mut UiSystem) {
        let Some(root) = ui.parent(self.view) else {
            return;
        };
        let (width, height) = (box_of(ui, root).width(), box_of(ui, root).height());
        let side = shown(ui, self.side).then(|| box_of(ui, self.side));
        let right = side.map_or(width, |b| b.x0);
        let top = box_of(ui, self.top).y1 + 1;
        // However its height was changed, the chat stands on the foot of the screen.
        let chat = box_of(ui, self.chat);
        let mut bottom = height - chat.height();
        put(
            ui,
            self.chat,
            Box2D::from_xywh(chat.x0, bottom, chat.width(), chat.height()),
        );

        if let Some(pages) = self.pages {
            let high = box_of(ui, self.side).height() - RADAR_HEIGHT;
            let b = box_of(ui, pages);
            put(
                ui,
                pages,
                Box2D::from_xywh(b.x0, RADAR_HEIGHT, b.width(), high),
            );
        }
        let high = box_of(ui, self.lower).height();
        put(
            ui,
            self.lower,
            Box2D::from_xywh(0, bottom - high, right, high),
        );
        if shown(ui, self.lower) {
            bottom -= high;
        }
        put(
            ui,
            self.view,
            Box2D::from_xywh(0, top, right.max(1), (bottom - top).max(1)),
        );
        if let Some(radar) = self.radar {
            let b = box_of(ui, radar);
            put(
                ui,
                radar,
                Box2D::from_xywh(right - b.width(), top, b.width(), b.height()),
            );
            if shown(ui, radar) == side.is_some() {
                ui.set_visible(radar, side.is_none());
            }
        }
    }
}

/// Which of the two interfaces drawn from these windows `ui` builds its screens for.
#[must_use]
pub fn interface(ui: &UiSystem) -> Interface {
    if ui.lib.arrange.is_some() {
        Interface::Fixed
    } else {
        Interface::Modern
    }
}

/// How far back the camera stands, as a share of its usual place, while the view is `side_open`
/// beside the side panel or not, over a chat `chat` pixels high. With the side panel open the view
/// is narrower and the camera stays close; a taller chat, which leaves a lower view, moves it back.
#[must_use]
pub fn camera_distance(side_open: bool, chat: i32) -> f32 {
    let taller =
        (chat.clamp(LOW_CHAT, HIGH_CHAT) - LOW_CHAT) as f32 / (HIGH_CHAT - LOW_CHAT) as f32;
    if side_open {
        1.0 + 0.1 * taller
    } else {
        1.1 + 0.5 * taller
    }
}

fn shown(ui: &UiSystem, h: ElemHandle) -> bool {
    ui.node(h).is_some_and(|n| n.region.flags.visible)
}

fn box_of(ui: &UiSystem, h: ElemHandle) -> Box2D {
    ui.node(h).map(|n| n.region.box_).unwrap_or_default()
}

fn put(ui: &mut UiSystem, h: ElemHandle, to: Box2D) {
    let b = box_of(ui, h);
    if (b.width(), b.height()) != (to.width(), to.height()) {
        ui.resize_to(h, to.width(), to.height());
    }
    if (b.x0, b.y0) != (to.x0, to.y0) {
        ui.move_to(h, to.x0, to.y0);
    }
}

/// The radar on the screen: the floating one or the one over the view, or the side panel's.
#[must_use]
pub fn shown_radar(ui: &UiSystem, root: ElemHandle) -> Option<ElemHandle> {
    [window::RADAR, SIDE_RADAR]
        .into_iter()
        .filter_map(|id| ui.get_child_recursive(root, id))
        .find(|h| ui.is_visible(*h))
}
