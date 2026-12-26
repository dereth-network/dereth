//! Classic window lifetimes, modal callbacks and composition over the game viewport.
use crate::{control_host::ControlHost, panels::*, widgets::Input, Command, Screen};

type Factory =
    fn(&str, dereth_primitives::LocalTime, &crate::resources::Resources) -> Option<Box<dyn Panel>>;
#[derive(Debug)]
struct Window {
    token: u64,
    key: String,
    panel: Box<dyn Panel>,
    controls: ControlHost,
    frame: PanelFrame,
    x: i32,
    y: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalPlacement {
    Hud,
    Centered,
    Fixed { x: i32, y: i32 },
}
impl ModalPlacement {
    fn for_panel(id: &str) -> Option<Self> {
        if id == "startup" {
            Some(Self::Fixed { x: 198, y: 174 })
        } else if id.starts_with("create-") {
            Some(Self::Fixed { x: 355, y: 174 })
        } else if matches!(id, "login" | "keyboard" | "key-edit") {
            Some(Self::Fixed { x: 199, y: 250 })
        } else {
            None
        }
    }
}
#[derive(Debug)]
struct Modal {
    placement: ModalPlacement,
    default_accept: bool,
    /// Whether a typed Y or O says yes to it, as N or C says no.
    yes_by_letter: bool,
    accept_label: String,
    reject_label: Option<String>,
    id: String,
    origin: u64,
    text: String,
    accept: Vec<PanelAction>,
    reject: Vec<PanelAction>,
    controls: ControlHost,
}
#[derive(Debug)]
pub struct Desktop {
    pub sounds: Vec<u32>,
    pub drag_payload: Option<DragPayload>,
    /// Something outside the interface took what the pointer carries as the button was let go:
    /// the release ends the drag and drops it nowhere.
    pub taken_elsewhere: bool,
    /// Whether the windows were last told of a drag in progress ([`Self::drag_over`]).
    drag_told: bool,
    factory: Factory,
    windows: Vec<Window>,
    modal: Option<Modal>,
    dialog_queue: std::collections::VecDeque<Modal>,
    next: u64,
    capture: Option<u64>,
    focus: Option<u64>,
    size: (u32, u32),
    stretched: bool,
    chat_expanded: bool,
    fonts: crate::renderer::FontMetrics,
    pub requests: Vec<UiRequest>,
    pub host_actions: Vec<HostAction>,
    pub host_origins: Vec<u64>,
    pub previews: Vec<Preview>,
    pub preview_owners: Vec<u64>,
    pub errors: Vec<String>,
    /// Where the modal box's commands start in the last screen drawn: what stands over the
    /// windows and under the box goes there.
    pub modal_at: usize,
    /// The game's panels a plugin hides, by the names plugins give them: their windows are
    /// neither drawn nor take the pointer.
    retail_hidden: std::collections::BTreeSet<String>,
}
impl Desktop {
    /// Whether a modal box is up.
    #[must_use]
    pub fn modal_up(&self) -> bool {
        self.modal.is_some()
    }

    /// Where the map page's map stands on screen, while a window shows it: the screen point of the
    /// map's own origin.
    #[must_use]
    pub fn map_origin(&self) -> Option<(i32, i32)> {
        let visible = self.visible_tokens();
        self.windows
            .iter()
            .filter(|w| visible.contains(&w.token))
            .find_map(|w| w.panel.map_origin().map(|(dx, dy)| (w.x + dx, w.y + dy)))
    }

    /// Where on screen the part of the map page's map that shows the world is, `(x, y, w, h)`,
    /// while a window shows it, and whether the pointer at `(x, y)` is over it with nothing of
    /// the interface's between.
    #[must_use]
    pub fn map_land(&self, (x, y): (i32, i32)) -> Option<((i32, i32, i32, i32), bool)> {
        let (ox, oy) = self.map_origin()?;
        let (lx, ly, w, h) = crate::panels::services::LAND_AREA;
        let land = rect(ox + lx, oy + ly, w, h);
        let visible = self.visible_tokens();
        let top = self.windows.iter().rev().find(|window| {
            let (w, h) = (window.frame.screen.width, window.frame.screen.height);
            visible.contains(&window.token)
                && if window.key == "hud" {
                    window.controls.contains_control(x - window.x, y - window.y)
                } else {
                    rect(window.x, window.y, w as i32, h as i32).contains(x, y)
                }
        });
        let over = self.modal.is_none()
            && land.contains(x, y)
            && top.is_some_and(|w| w.panel.map_origin().is_some());
        Some(((land.x, land.y, land.w, land.h), over))
    }

    /// Where coordinates north and east fall on screen on the map page's map, `frame` of the
    /// world where it shows only part of it, while a window shows it; `None` for a place off the
    /// map's picture.
    #[must_use]
    pub fn map_point(
        &self,
        frame: Option<dereth_client_contract::panels::map::MapFrame>,
        north: f64,
        east: f64,
    ) -> Option<(i32, i32)> {
        let (ox, oy) = self.map_origin()?;
        let at = crate::panels::services::world::page_marker(frame, north, east)?;
        crate::panels::services::world::on_map(at).then_some((ox + at.0, oy + at.1))
    }

    pub fn layout(&self) -> Layout {
        Layout {
            size: self.size,
            stretched: self.stretched,
            chat_expanded: self.chat_expanded,
        }
    }
    fn panel_context<'a>(&self, context: &Context<'a>) -> Context<'a> {
        Context {
            layout: self.layout(),
            ..*context
        }
    }
    pub fn set_fonts(&mut self, fonts: crate::renderer::FontMetrics) {
        self.fonts = fonts.clone();
        for window in &mut self.windows {
            window.controls.set_fonts(fonts.clone());
        }
        for modal in self.modal.iter_mut().chain(self.dialog_queue.iter_mut()) {
            modal.controls.set_fonts(fonts.clone());
        }
    }

    pub fn update_drag_preview(
        &mut self,
        game: &dyn GameView,
        pointer: Option<(i32, i32)>,
        ready: bool,
    ) {
        let dragged = match self.drag_payload {
            Some(DragPayload::Object(id)) | Some(DragPayload::Shortcut { object: id, .. }) => {
                Some(id)
            }
            _ => None,
        };
        let spell = matches!(self.drag_payload, Some(DragPayload::Spell(_)));
        let visible = self.visible_tokens();
        for window in &mut self.windows {
            let pointer = pointer
                .filter(|_| self.modal.is_none() && visible.contains(&window.token))
                .map(|(x, y)| (x - window.x, y - window.y));
            window
                .controls
                .update_item_drop_preview(game, dragged, pointer, ready, 0);
            window.controls.update_slot_hint(pointer.filter(|_| spell));
        }
    }
    /// Tell every window where a dragged item is (`pointer` in the desktop's coordinates), each
    /// frame of the drag, and once more when the drag has ended. A window hears the pointer only
    /// while it is shown, no dialog is up, and the pointer is over it.
    pub fn drag_over(&mut self, pointer: Option<(i32, i32)>, context: &Context<'_>) {
        let dragged = match self.drag_payload {
            Some(DragPayload::Object(id)) | Some(DragPayload::Shortcut { object: id, .. }) => {
                Some(id)
            }
            _ => None,
        };
        if dragged.is_none() && !self.drag_told {
            return;
        }
        self.drag_told = dragged.is_some();
        let visible = self.visible_tokens();
        let events: Vec<_> = self
            .windows
            .iter()
            .map(|w| {
                let at = pointer
                    .filter(|_| dragged.is_some() && self.modal.is_none())
                    .filter(|_| visible.contains(&w.token))
                    .map(|(x, y)| (x - w.x, y - w.y))
                    .filter(|&(x, y)| {
                        rect(
                            0,
                            0,
                            w.frame.screen.width as i32,
                            w.frame.screen.height as i32,
                        )
                        .contains(x, y)
                    });
                (
                    w.token,
                    ControlEvent::DragOver {
                        object: dragged,
                        at,
                    },
                )
            })
            .collect();
        for (token, event) in events {
            self.dispatch(token, event, context);
        }
        self.refresh(context);
    }
    /// Close whatever a shown window has open over itself (a flyout), as Escape does first;
    /// whether anything was closed.
    pub fn dismiss(&mut self, context: &Context<'_>) -> bool {
        if self.modal.is_some() {
            return false;
        }
        let visible = self.visible_tokens();
        let mut dismissed = false;
        for w in self.windows.iter_mut().rev() {
            if visible.contains(&w.token) && w.panel.dismiss() {
                dismissed = true;
                break;
            }
        }
        if dismissed {
            self.refresh(context);
        }
        dismissed
    }
    /// Whether a point is on a window's overlay (a flyout and its button), which takes the
    /// pointer from a preview beneath it.
    pub fn overlay_at(&self, x: i32, y: i32) -> bool {
        if self.modal.is_some() {
            return false;
        }
        let visible = self.visible_tokens();
        self.windows
            .iter()
            .rev()
            .filter(|w| visible.contains(&w.token))
            .find(|w| {
                rect(
                    w.x,
                    w.y,
                    w.frame.screen.width as i32,
                    w.frame.screen.height as i32,
                )
                .contains(x, y)
            })
            .is_some_and(|w| w.controls.overlay_at(x - w.x, y - w.y))
    }
    pub fn item_at(&self, x: i32, y: i32) -> Option<ObjectId> {
        if self.modal.is_some() {
            return None;
        }
        let visible = self.visible_tokens();
        self.windows
            .iter()
            .rev()
            .filter(|w| visible.contains(&w.token))
            .find_map(|w| w.controls.item_at(x - w.x, y - w.y))
    }
    /// What the control under `(x, y)` says of itself: the topmost window there decides, and a
    /// dialog keeps every window quiet. With no control there, a window may still speak for its
    /// bare ground, with an empty id.
    pub fn hover_at(&self, x: i32, y: i32, context: &Context<'_>) -> Option<crate::panels::Hover> {
        if self.modal.is_some() {
            return None;
        }
        let current = self.panel_context(context);
        let visible = self.visible_tokens();
        // An open list lies over everything, past its window if it must.
        let open_list = self
            .windows
            .iter()
            .rev()
            .filter(|w| visible.contains(&w.token))
            .find_map(|w| Some((w, w.controls.popup_row_at(x - w.x, y - w.y)?)));
        if let Some((w, (id, row))) = open_list {
            let at = crate::panels::HoverPoint {
                id,
                x: x - w.x,
                y: y - w.y,
                item: None,
                row: Some(row),
            };
            return w.panel.hover(at, &current);
        }
        let w = self.windows.iter().rev().find(|w| {
            visible.contains(&w.token)
                && rect(
                    w.x,
                    w.y,
                    w.frame.screen.width as i32,
                    w.frame.screen.height as i32,
                )
                .contains(x, y)
                && w.controls.control_id_at(x - w.x, y - w.y).is_some()
        });
        let Some(w) = w else {
            return self
                .windows
                .iter()
                .rev()
                .filter(|w| visible.contains(&w.token))
                .find_map(|w| {
                    let at = crate::panels::HoverPoint {
                        id: "",
                        x: x - w.x,
                        y: y - w.y,
                        item: None,
                        row: None,
                    };
                    w.panel.hover(at, &current)
                });
        };
        let (x, y) = (x - w.x, y - w.y);
        let at = crate::panels::HoverPoint {
            id: w.controls.control_id_at(x, y)?,
            x,
            y,
            item: w.controls.item_at(x, y).filter(|id| id.0 != 0),
            row: w.controls.list_row_at(x, y),
        };
        w.panel.hover(at, &current)
    }
    fn visible_tokens(&self) -> std::collections::BTreeSet<u64> {
        let external = self
            .windows
            .iter()
            .any(|w| matches!(w.key.as_str(), "vendor" | "external-container"));
        let right = self
            .windows
            .iter()
            .rev()
            .find(|w| right_pane(&w.key))
            .map(|w| w.token);
        self.windows
            .iter()
            .filter(|w| !right_pane(&w.key) || Some(w.token) == right)
            .filter(|w| !external || !matches!(w.key.as_str(), "combat" | "spell-favorites"))
            .filter(|w| {
                !self
                    .retail_hidden
                    .iter()
                    .any(|panel| hides_window(panel, &w.key))
            })
            .map(|w| w.token)
            .collect()
    }

    /// The game's panels a plugin hides now, by the names plugins give them.
    pub fn set_retail_hidden(&mut self, hidden: std::collections::BTreeSet<String>) {
        self.retail_hidden = hidden;
    }
    pub fn focused_control(&self) -> Option<&str> {
        self.windows
            .iter()
            .find(|w| Some(w.token) == self.focus)?
            .controls
            .focused_control()
    }
    pub fn modal_open(&self) -> bool {
        self.modal.is_some()
    }
    pub fn modal_button_rect(&self, accept: bool) -> Option<crate::widgets::Rect> {
        let frame = Self::modal_frame(self.size, self.stretched, self.modal.as_ref()?);
        frame
            .controls
            .into_iter()
            .find(|c| c.id == if accept { "accept" } else { "cancel" })
            .map(|c| c.rect)
    }
    pub fn game_rect(&self) -> crate::widgets::Rect {
        let mut r = self.layout().regions().world;
        // With no side panel open the world runs to the window's right edge.
        if !self.windows.iter().any(|w| right_pane(&w.key)) {
            r.w = i32::try_from(self.size.0).unwrap_or(r.w).max(r.w);
        }
        let visible = self.visible_tokens();
        if let Some(w) = self.windows.iter().rev().find(|w| {
            visible.contains(&w.token)
                && matches!(
                    w.key.as_str(),
                    "trade"
                        | "vendor"
                        | "external-container"
                        | "salvage"
                        | "maintenance"
                        | "combat"
                        | "spell-favorites"
                )
        }) {
            r.h = (w.y - r.y + 1).max(0);
        }
        r
    }
    /// Whether a notice is showing over the side column.
    #[must_use]
    pub fn side_notice_showing(&self) -> bool {
        self.modal
            .as_ref()
            .is_some_and(|m| matches!(m.placement, ModalPlacement::Hud))
    }
    pub fn show_dialog(
        &mut self,
        id: String,
        text: String,
        accept: Vec<PanelAction>,
        reject: Vec<PanelAction>,
    ) {
        if let Some(existing) = self
            .modal
            .as_mut()
            .filter(|m| m.id == id)
            .or_else(|| self.dialog_queue.iter_mut().find(|m| m.id == id))
        {
            existing.text = text;
            existing.accept = accept;
            existing.reject = reject;
            return;
        }
        let modal = Modal {
            placement: if self.is_open("hud") {
                ModalPlacement::Hud
            } else {
                self.windows
                    .iter()
                    .rev()
                    .find_map(|w| ModalPlacement::for_panel(w.panel.id()))
                    .unwrap_or(ModalPlacement::Centered)
            },
            default_accept: self
                .windows
                .iter()
                .rev()
                .find_map(|w| Self::pregame_dialog_default(w.panel.id()))
                .unwrap_or(false),
            accept_label: "Yes".into(),
            reject_label: Some("No".into()),
            yes_by_letter: true,
            id,
            origin: 0,
            text,
            accept,
            reject,
            controls: ControlHost::new(self.fonts.clone()),
        };
        if self.modal.is_none() {
            self.modal = Some(modal);
        } else {
            self.dialog_queue.push_back(modal);
        }
        self.capture = None;
    }
    fn pregame_dialog_default(id: &str) -> Option<bool> {
        if id.starts_with("create-") || matches!(id, "keyboard" | "key-edit") {
            Some(true)
        } else if id == "login" {
            Some(false)
        } else {
            None
        }
    }
    pub fn set_dialog_default(&mut self, id: &str, accept: bool) {
        for modal in self.modal.iter_mut().chain(self.dialog_queue.iter_mut()) {
            if modal.id == id {
                modal.default_accept = accept;
            }
        }
    }
    /// Whether a typed Y or O says yes to box `id`; with it off, only its accept button does.
    pub fn set_dialog_yes_by_letter(&mut self, id: &str, on: bool) {
        for modal in self.modal.iter_mut().chain(self.dialog_queue.iter_mut()) {
            if modal.id == id {
                modal.yes_by_letter = on;
            }
        }
    }
    pub fn set_dialog_placement(&mut self, id: &str, placement: ModalPlacement) {
        for modal in self.modal.iter_mut().chain(self.dialog_queue.iter_mut()) {
            if modal.id == id {
                modal.placement = placement;
            }
        }
    }
    /// Whether the box `id` is up or waiting its turn.
    #[must_use]
    pub fn dialog_showing(&self, id: &str) -> bool {
        self.modal
            .iter()
            .chain(self.dialog_queue.iter())
            .any(|m| m.id == id)
    }
    pub fn dismiss_dialog(&mut self, id: &str) {
        self.dialog_queue.retain(|m| m.id != id);
        if self.modal.as_ref().is_some_and(|m| m.id == id) {
            self.modal = self.dialog_queue.pop_front();
        }
    }
    pub fn set_dialog_labels(&mut self, id: &str, accept: String, reject: Option<String>) {
        if let Some(m) = self
            .modal
            .as_mut()
            .filter(|m| m.id == id)
            .or_else(|| self.dialog_queue.iter_mut().find(|m| m.id == id))
        {
            m.accept_label = accept;
            m.reject_label = reject;
        }
    }
    fn answer_modal(&mut self, accepted: bool, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        if let Some(modal) = self.modal.take() {
            self.apply(
                modal.origin,
                if accepted { modal.accept } else { modal.reject },
                context,
            );
        }
        if self.modal.is_none() {
            self.modal = self.dialog_queue.pop_front();
        }
    }
    /// Give control `id` the keyboard focus; an empty id takes the focus from every control.
    pub fn focus_control(&mut self, id: &str) -> bool {
        if id.is_empty() {
            for w in &mut self.windows {
                w.controls.focus_control("");
            }
            return true;
        }
        let visible = self.visible_tokens();
        for w in self.windows.iter_mut().rev() {
            if !visible.contains(&w.token) {
                continue;
            }
            if w.controls.focus_control(id) {
                self.focus = Some(w.token);
                return true;
            }
        }
        false
    }
    pub fn dispatch_panel(&mut self, id: &str, event: ControlEvent, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        if let Some(token) = self.windows.iter().find(|w| w.key == id).map(|w| w.token) {
            self.dispatch(token, event, context);
        }
    }
    /// Complete only the HUD entry's focus changes between keyboard events.
    pub fn finish_chat_focus(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let hud = self
            .windows
            .iter()
            .find(|w| w.key == "hud")
            .map(|w| w.token);
        let mut retained = Vec::new();
        for (action, origin) in std::mem::take(&mut self.host_actions)
            .into_iter()
            .zip(std::mem::take(&mut self.host_origins))
        {
            if Some(origin) == hud {
                if let HostAction::FocusControl(id) = &action {
                    if id.is_empty() || id == "chat:input" {
                        if let Some(window) = self.windows.iter_mut().find(|w| Some(w.token) == hud)
                        {
                            window.frame = crate::panels::era_frame(window.panel.as_mut(), context);
                            window.controls.sync(&window.frame);
                        }
                        self.focus_control(id);
                        continue;
                    }
                }
            }
            retained.push((action, origin));
        }
        (self.host_actions, self.host_origins) = retained.into_iter().unzip();
    }
    pub fn apply_chat_entry(
        &mut self,
        update: dereth_client_contract::chat::entry::EntryUpdate,
        context: &Context<'_>,
    ) {
        let current = self.panel_context(context);
        let context = &current;
        let cursor = update.cursor;
        let focus = update.focus;
        self.dispatch_panel("hud", ControlEvent::ChatEntry(update), context);
        if let Some(window) = self.windows.iter_mut().find(|w| w.key == "hud") {
            window.frame = crate::panels::era_frame(window.panel.as_mut(), context);
            window.controls.sync(&window.frame);
            window.controls.place_caret("chat:input", cursor);
        }
        if focus {
            self.focus_control("chat:input");
        }
    }
    pub fn active_regions(&self) -> (String, String) {
        let mut right = String::new();
        let mut bottom = String::new();
        for w in &self.windows {
            if matches!(
                w.key.as_str(),
                "trade" | "vendor" | "external-container" | "salvage" | "maintenance"
            ) {
                bottom = w.key.clone();
            } else if !matches!(
                w.key.as_str(),
                "hud" | "chat" | "radar" | "vitals" | "shortcuts" | "spell-favorites" | "combat"
            ) {
                right = w.key.clone();
            }
        }
        (right, bottom)
    }
    /// What the copy key copies: the focused window's selection, else the selection of a
    /// window that does not take the focus, such as the chat log's.
    pub fn selected_text(&self) -> Option<String> {
        let of = |w: &Window| {
            w.controls
                .selected_text()
                .or_else(|| w.panel.selected_text())
        };
        self.windows
            .iter()
            .find(|w| Some(w.token) == self.focus)
            .and_then(of)
            .or_else(|| self.windows.iter().find_map(of))
    }
    pub fn editing(&self) -> bool {
        self.windows
            .iter()
            .find(|w| Some(w.token) == self.focus)
            .is_some_and(|w| w.controls.editing())
    }
    pub fn new(factory: Factory, size: (u32, u32)) -> Self {
        Self {
            sounds: vec![],
            drag_payload: None,
            taken_elsewhere: false,
            drag_told: false,
            factory,
            windows: vec![],
            modal: None,
            dialog_queue: Default::default(),
            next: 1,
            capture: None,
            focus: None,
            size,
            stretched: false,
            chat_expanded: false,
            fonts: Default::default(),
            requests: vec![],
            host_actions: vec![],
            host_origins: vec![],
            previews: vec![],
            preview_owners: vec![],
            errors: vec![],
            modal_at: 0,
            retail_hidden: std::collections::BTreeSet::new(),
        }
    }
    /// Open panel `id` on `object` (or bring it forward and point it at `object`).
    pub fn open_object(&mut self, id: &str, object: ObjectId, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        if let Some(token) = self.open(id, context) {
            if let Some(w) = self.windows.iter_mut().find(|w| w.token == token) {
                w.panel.set_object(object);
            }
        }
    }
    pub fn is_open(&self, id: &str) -> bool {
        self.windows
            .iter()
            .any(|w| w.key == id || w.panel.id() == id)
    }
    pub fn focused_panel(&self) -> Option<&str> {
        self.windows
            .iter()
            .find(|w| Some(w.token) == self.focus)
            .map(|w| w.key.as_str())
    }
    pub fn panel_at(&self, x: i32, y: i32) -> Option<&str> {
        let visible = self.visible_tokens();
        self.windows
            .iter()
            .rev()
            .find(|w| {
                visible.contains(&w.token)
                    && rect(
                        w.x,
                        w.y,
                        w.frame.screen.width as i32,
                        w.frame.screen.height as i32,
                    )
                    .contains(x, y)
            })
            .map(|w| w.key.as_str())
    }
    pub fn is_visible(&self, id: &str) -> bool {
        let visible = self.visible_tokens();
        self.windows
            .iter()
            .any(|w| (w.key == id || w.panel.id() == id) && visible.contains(&w.token))
    }
    fn deactivate_token(&mut self, token: u64, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let events = self
            .windows
            .iter_mut()
            .find(|w| w.token == token)
            .map(|w| w.controls.deactivate(context.now))
            .unwrap_or_default();
        if self.capture == Some(token) {
            self.capture = None;
        }
        for event in events {
            self.dispatch(token, event, context);
        }
    }
    fn release_inactive(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let visible = self.visible_tokens();
        let inactive: Vec<_> = self
            .windows
            .iter()
            .filter(|w| {
                self.modal.is_some() || !visible.contains(&w.token) || Some(w.token) != self.focus
            })
            .map(|w| w.token)
            .collect();
        for token in inactive {
            self.deactivate_token(token, context);
        }
    }
    /// State-driven teardown must not invoke the user's close-button request.
    pub fn remove_visual(&mut self, id: &str, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let tokens: Vec<_> = self
            .windows
            .iter()
            .filter(|w| w.key == id || w.panel.id() == id)
            .map(|w| w.token)
            .collect();
        for token in tokens {
            self.deactivate_token(token, context);
            self.windows.retain(|w| w.token != token);
            if self.focus == Some(token) {
                self.focus = self.windows.last().map(|w| w.token);
            }
        }
        self.fit_bottom_windows(context);
    }
    pub fn close(&mut self, id: &str, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        if let Some((token, key)) = self
            .windows
            .iter()
            .find(|w| w.key == id || w.panel.id() == id)
            .map(|w| (w.token, w.key.clone()))
        {
            let shown = self.shown_pane() == Some(token);
            self.deactivate_token(token, context);
            self.dispatch(token, ControlEvent::Activate("close".into()), context);
            self.windows.retain(|w| w.token != token);
            if self.focus == Some(token) {
                self.focus = self.windows.last().map(|w| w.token);
            }
            if shown && right_pane(&key) {
                self.close_retained_panes(context);
            }
            self.fit_bottom_windows(context);
        }
    }
    /// Whether `token` is a spell's examination shown over the spellbook: closing it brings the
    /// spellbook back rather than closing the side panel.
    fn spell_examination_over_spellbook(&self, token: u64) -> bool {
        let mut panes = self.windows.iter().rev().filter(|w| right_pane(&w.key));
        panes
            .next()
            .is_some_and(|w| w.token == token && w.key == "examine-spell")
            && panes
                .next()
                .is_some_and(|w| matches!(w.key.as_str(), "spellbook" | "components"))
    }
    /// The side panel's page on show, if any.
    fn shown_pane(&self) -> Option<u64> {
        self.windows
            .iter()
            .rev()
            .find(|w| right_pane(&w.key))
            .map(|w| w.token)
    }
    /// The side panel shows one page at a time, and closing the page on show closes the side
    /// panel: the pages it replaced earlier (kept so a page returns as it was left) close too,
    /// rather than coming back into view.
    fn close_retained_panes(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let keys: Vec<String> = self
            .windows
            .iter()
            .filter(|w| right_pane(&w.key))
            .map(|w| w.key.clone())
            .collect();
        for key in keys {
            if let Some(token) = self.windows.iter().find(|w| w.key == key).map(|w| w.token) {
                self.deactivate_token(token, context);
                self.dispatch(token, ControlEvent::Activate("close".into()), context);
                self.windows.retain(|w| w.token != token);
            }
        }
        self.focus = self.windows.last().map(|w| w.token);
    }
    pub fn close_all(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let tokens: Vec<_> = self.windows.iter().map(|w| w.token).collect();
        for token in tokens {
            self.deactivate_token(token, context);
            self.dispatch(token, ControlEvent::Activate("close".into()), context);
        }
        self.windows.clear();
        self.modal = None;
        self.dialog_queue.clear();
        self.capture = None;
        self.focus = None;
    }
    /// Close the panels of the systems the world lacks, as it comes to lack them.
    pub fn close_what_the_world_lacks(&mut self, context: &Context<'_>) {
        let features = context.game.era_features();
        let lacking: Vec<String> = self
            .windows
            .iter()
            .filter(|w| crate::panels::era_refuses(&w.key, features))
            .map(|w| w.key.clone())
            .collect();
        for key in lacking {
            self.close(&key, context);
        }
    }

    /// Open the panel `id`, or bring it up. A panel of a system the world lacks stays shut,
    /// whichever key, button or server notice asks.
    pub fn open(&mut self, id: &str, context: &Context<'_>) -> Option<u64> {
        if crate::panels::era_refuses(id, context.game.era_features()) {
            return None;
        }
        self.stretched = context.classic.stretched();
        let current = self.panel_context(context);
        let context = &current;
        let service = matches!(id, "trade" | "maintenance" | "salvage");
        if service
            || matches!(
                id,
                "vendor" | "external-container" | "combat" | "spell-favorites"
            )
        {
            for other in ["trade", "maintenance", "salvage"] {
                if other != id {
                    self.close(other, context);
                }
            }
        }
        if service {
            if self.is_open("external-container") {
                self.host_actions.push(HostAction::CloseGroundForced);
                self.host_origins.push(0);
            }
            self.host_actions.push(HostAction::CombatMode(1));
            self.host_origins.push(0);
            self.close("combat", context);
            self.close("spell-favorites", context);
        }
        if (service || id == "external-container") && self.is_open("vendor") {
            self.remove_visual("vendor", context);
            self.host_actions.push(HostAction::CloseVendorForced);
            self.host_origins.push(0);
        }
        if service || id == "vendor" {
            self.remove_visual("external-container", context);
        }
        if let Some(i) = self.windows.iter().position(|w| w.key == id) {
            let w = self.windows.remove(i);
            let token = w.token;
            self.windows.push(w);
            self.focus = Some(token);
            self.release_inactive(context);
            return Some(token);
        }
        let Some(mut panel) = (self.factory)(id, context.now, context.resources) else {
            self.errors.push(format!("Unknown classic panel: {id}"));
            return None;
        };
        let wide = matches!(
            id,
            "trade"
                | "vendor"
                | "external-container"
                | "salvage"
                | "maintenance"
                | "combat"
                | "spell-favorites"
        );
        let full = id == "hud" || crate::panels::pregame::IDS.contains(&id);
        let regions = crate::panels::hud::regions_stretched(
            self.size.0,
            self.size.1,
            context.classic.stretched(),
            self.chat_expanded,
        );
        panel.set_layout(context.layout);
        panel.resize(
            if full {
                self.size.0
            } else if wide {
                self.bottom_width()
            } else {
                300
            },
            if full {
                self.size.1
            } else {
                regions.right.h as u32
            },
        );
        let frame = crate::panels::era_frame(panel.as_mut(), context);
        let (x, y) = if id == "help-chargen" {
            (2, 26)
        } else if id == "help-game" {
            (self.size.0 as i32 - 300, self.size.1 as i32 - 452)
        } else if wide {
            (0, regions.bottom.y - frame.screen.height as i32)
        } else if frame.screen.width >= self.size.0 {
            (0, 0)
        } else {
            (
                (self.size.0 - frame.screen.width.min(self.size.0)) as i32,
                regions.right.y,
            )
        };
        let token = self.next;
        self.next += 1;
        let mut controls = ControlHost::new(context.resources.fonts.clone());
        controls.sync(&frame);
        self.windows.push(Window {
            token,
            key: id.into(),
            panel,
            controls,
            frame,
            x,
            y,
        });
        self.focus = Some(token);
        self.release_inactive(context);
        self.dispatch(token, ControlEvent::Tick, context);
        self.fit_bottom_windows(context);
        Some(token)
    }
    /// The width of a window docked under the 3D view: the view's, which is the whole window
    /// without a side panel page and stops at the side column with one.
    fn bottom_width(&self) -> u32 {
        if self.windows.iter().any(|w| right_pane(&w.key)) {
            self.size.0.saturating_sub(309)
        } else {
            self.size.0
        }
    }
    /// Re-lay out the windows docked under the 3D view when the side panel opens or closes.
    fn fit_bottom_windows(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let width = self.bottom_width();
        let regions = self.layout().regions();
        for w in &mut self.windows {
            if !bottom_window(&w.key) {
                continue;
            }
            if w.frame.screen.width != width {
                w.panel.resize(width, regions.right.h as u32);
                w.panel.set_layout(context.layout);
                w.frame = crate::panels::era_frame(w.panel.as_mut(), context);
                w.controls.sync(&w.frame);
            }
            w.x = 0;
            w.y = regions.bottom.y - w.frame.screen.height as i32;
        }
    }
    pub fn set_position(&mut self, id: &str, x: i32, y: i32) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.key == id) {
            w.x = x;
            w.y = y;
        }
    }
    pub fn resize(&mut self, size: (u32, u32), context: &Context<'_>) {
        self.stretched = context.classic.stretched();
        self.size = size;
        let bottom_width = self.bottom_width();
        let current = self.panel_context(context);
        let context = &current;
        for w in &mut self.windows {
            let r = crate::panels::hud::regions_stretched(
                size.0,
                size.1,
                context.classic.stretched(),
                self.chat_expanded,
            );
            let full = w.key == "hud" || crate::panels::pregame::IDS.contains(&w.key.as_str());
            let bottom = bottom_window(&w.key);
            w.panel.set_layout(context.layout);
            w.panel.resize(
                if full {
                    size.0
                } else if bottom {
                    bottom_width
                } else {
                    300
                },
                if full { size.1 } else { r.right.h as u32 },
            );
            w.panel.set_layout(context.layout);
            w.frame = crate::panels::era_frame(w.panel.as_mut(), context);
            (w.x, w.y) = if w.key == "help-chargen" {
                (2, 26)
            } else if w.key == "help-game" {
                (size.0 as i32 - 300, size.1 as i32 - 452)
            } else if full {
                (0, 0)
            } else if bottom {
                (0, r.bottom.y - w.frame.screen.height as i32)
            } else {
                (r.right.x, r.right.y)
            };
        }
        self.refresh(context);
    }
    /// The pointer's button came up outside every window: a window that was holding the press
    /// lets it go.
    pub fn release_pointer(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        if let Some(token) = self.capture.take() {
            if let Some(w) = self.windows.iter_mut().find(|w| w.token == token) {
                w.controls.handle(Input::Cancel, context.now);
            }
            self.refresh(context);
        }
    }
    /// Whether a window is holding the pointer's press.
    #[must_use]
    pub fn holds_pointer(&self) -> bool {
        self.capture.is_some()
    }
    pub fn pointer_over_panel(&self, x: i32, y: i32) -> bool {
        self.over(x, y, false)
    }
    /// Whether one of the interface's own boxes, panels or controls stands at `(x, y)`: a screen
    /// that fills the window (the world's HUD, a screen before the world) only where one of its
    /// controls is, its bare ground being no control.
    #[must_use]
    pub fn game_control_at(&self, x: i32, y: i32) -> bool {
        self.over(x, y, true)
    }
    fn over(&self, x: i32, y: i32, screens_by_controls: bool) -> bool {
        let visible = self.visible_tokens();
        // A notice over the side column covers only its own rectangle; any other dialog covers
        // the whole window.
        let modal = self.modal.as_ref().is_some_and(|m| {
            m.placement != ModalPlacement::Hud || {
                let (w, h) = (self.size.0 as i32, self.size.1 as i32);
                let (top, height) = if self.stretched {
                    (53, h - 143)
                } else {
                    (h - 427, 337)
                };
                rect(w - 300, top, 300, height).contains(x, y)
            }
        });
        modal
            || self.windows.iter().rev().any(|w| {
                if !visible.contains(&w.token) {
                    return false;
                }
                if w.key == "hud"
                    || (screens_by_controls
                        && crate::panels::pregame::IDS.contains(&w.key.as_str()))
                {
                    return w.controls.contains_control(x - w.x, y - w.y);
                }
                rect(
                    w.x,
                    w.y,
                    w.frame.screen.width as i32,
                    w.frame.screen.height as i32,
                )
                .contains(x, y)
            })
    }
    pub fn pointer_art(&self, x: i32, y: i32) -> Option<Command> {
        if self.modal.is_some() {
            return None;
        }
        let visible = self.visible_tokens();
        let w = self.windows.iter().rev().find(|w| {
            visible.contains(&w.token)
                && rect(
                    w.x,
                    w.y,
                    w.frame.screen.width as i32,
                    w.frame.screen.height as i32,
                )
                .contains(x, y)
        })?;
        let (did, width, height) = w.panel.pointer_art(x - w.x, y - w.y)?;
        Some(Command::Image {
            did,
            x,
            y,
            width,
            height,
            clip: None,
            color_key: None,
            key_bits: None,
            tile: false,
        })
    }
    pub fn tick(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let tokens: Vec<_> = self.windows.iter().map(|w| w.token).collect();
        for token in tokens {
            self.dispatch(token, ControlEvent::Tick, context);
        }
        // A window kept out of sight (a side page another page covers) shows nothing open over
        // itself when it comes back.
        let visible = self.visible_tokens();
        for w in &mut self.windows {
            if !visible.contains(&w.token) {
                w.panel.dismiss();
            }
        }
        self.refresh(context);
    }
    pub fn tick_controls(&mut self, now: f64, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        let visible = self.visible_tokens();
        let mut events = vec![];
        for window in &mut self.windows {
            if visible.contains(&window.token) {
                events.extend(
                    window
                        .controls
                        .tick(now)
                        .into_iter()
                        .map(|event| (window.token, event)),
                );
            }
        }
        if let Some(modal) = &mut self.modal {
            modal.controls.tick(now);
        }
        for (token, event) in events {
            self.dispatch(token, event, context);
        }
    }
    pub fn dispatch(&mut self, token: u64, event: ControlEvent, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        if let Some(w) = self.windows.iter_mut().find(|w| w.token == token) {
            let actions = w.panel.event(event, context);
            self.apply(token, actions, context);
        }
    }
    pub fn apply(&mut self, origin: u64, actions: Vec<PanelAction>, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        for action in actions {
            match action {
                PanelAction::SetChatExpanded(expanded) => {
                    self.chat_expanded = expanded;
                    self.resize(self.size, context);
                }
                PanelAction::Toggle(id) => {
                    if self.is_visible(&id) {
                        self.close(&id, context);
                    } else {
                        self.open(&id, context);
                    }
                }
                PanelAction::BeginDrag(payload) => self.drag_payload = Some(payload),
                PanelAction::Game(request) => self.requests.push(request),
                PanelAction::Host(request) => {
                    self.host_actions.push(request);
                    self.host_origins.push(origin);
                }
                PanelAction::Control(event) => self.dispatch(origin, event, context),
                PanelAction::Open(id) => {
                    self.open(&id, context);
                }
                PanelAction::OpenObject { id, object } => {
                    // Examining an object asks the server for its appraisal; the panel shows
                    // "Receiving information..." until the answer arrives.
                    if id == "examine" && object.0 != 0 {
                        self.requests.push(UiRequest::Examine(object));
                    }
                    self.open_object(&id, object, context);
                }
                PanelAction::OpenSpell { id, spell } => {
                    if let Some(token) = self.open(&id, context) {
                        if let Some(w) = self.windows.iter_mut().find(|w| w.token == token) {
                            w.panel.set_spell(spell);
                        }
                    }
                }
                PanelAction::Close => {
                    let pane = self.shown_pane() == Some(origin);
                    let covered = self.spell_examination_over_spellbook(origin);
                    self.deactivate_token(origin, context);
                    self.windows.retain(|w| w.token != origin);
                    self.focus = self.windows.last().map(|w| w.token);
                    if pane && !covered {
                        self.close_retained_panes(context);
                    }
                    self.fit_bottom_windows(context);
                }
                PanelAction::Question {
                    id,
                    text,
                    accept,
                    reject,
                } => {
                    self.apply(
                        origin,
                        vec![PanelAction::Confirm {
                            id: id.clone(),
                            text,
                            accept,
                        }],
                        context,
                    );
                    if let Some(dialog) = self
                        .modal
                        .as_mut()
                        .filter(|m| m.id == id)
                        .or_else(|| self.dialog_queue.iter_mut().find(|m| m.id == id))
                    {
                        dialog.reject = reject;
                    }
                }
                PanelAction::Message { id, text, accept } => {
                    self.apply(
                        origin,
                        vec![PanelAction::Confirm {
                            id: id.clone(),
                            text,
                            accept,
                        }],
                        context,
                    );
                    self.set_dialog_labels(&id, "OK".into(), None);
                    self.set_dialog_default(&id, true);
                }
                PanelAction::Confirm { id, text, accept } => {
                    self.show_dialog(id.clone(), text, accept, vec![]);
                    if let Some(accept) = self
                        .windows
                        .iter()
                        .find(|w| w.token == origin)
                        .and_then(|w| Self::pregame_dialog_default(w.panel.id()))
                    {
                        self.set_dialog_default(&id, accept);
                    }
                    if let Some(placement) = self
                        .windows
                        .iter()
                        .find(|w| w.token == origin)
                        .and_then(|w| ModalPlacement::for_panel(w.panel.id()))
                    {
                        self.set_dialog_placement(&id, placement);
                    }
                    if let Some(modal) = self.modal.as_mut().filter(|m| m.id == id) {
                        modal.origin = origin;
                    }
                    for modal in self.dialog_queue.iter_mut().filter(|m| m.id == id) {
                        modal.origin = origin;
                    }
                }
            }
        }
    }
    fn refresh(&mut self, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        self.release_inactive(context);
        self.fit_bottom_windows(context);
        for w in &mut self.windows {
            w.panel.set_layout(context.layout);
            w.frame = crate::panels::era_frame(w.panel.as_mut(), context);
            w.controls.sync(&w.frame);
        }
    }
    /// Where the modal box stands, while one is up.
    #[must_use]
    pub fn modal_rect(&self) -> Option<crate::widgets::Rect> {
        let (x, y, w, h) = Self::modal_place(self.size, self.stretched, self.modal.as_ref()?);
        Some(rect(x, y, w, h))
    }
    fn modal_place(size: (u32, u32), stretched: bool, modal: &Modal) -> (i32, i32, i32, i32) {
        match modal.placement {
            ModalPlacement::Hud => (
                size.0 as i32 - 300,
                if stretched { 53 } else { size.1 as i32 - 427 },
                300,
                if stretched { size.1 as i32 - 143 } else { 337 },
            ),
            ModalPlacement::Centered => (
                (size.0 as i32 - 403) / 2,
                (size.1 as i32 - 253) / 2,
                403,
                253,
            ),
            ModalPlacement::Fixed { x, y } => (x, y, 403, 253),
        }
    }
    fn modal_frame(size: (u32, u32), stretched: bool, modal: &Modal) -> PanelFrame {
        let mut f = PanelFrame::new(size.0, size.1);
        let (x, y, w, h) = Self::modal_place(size, stretched, modal);
        let hud = modal.placement == ModalPlacement::Hud;
        f.image(
            if hud { "0600128A" } else { "06000523" },
            rect(x, y, w, h),
            hud,
            false,
        );
        f.text_box(
            rect(x + 20, y + 20, w - 40, h - 100),
            &modal.text,
            "times-25-11",
            0xfffafaf0,
            TextAlign::Center,
            true,
            None,
        );
        f.button(
            "accept",
            rect(
                x + if modal.reject_label.is_some() {
                    30
                } else {
                    w / 2 - 50
                },
                y + h - 50,
                100,
                36,
            ),
            &modal.accept_label,
            true,
        );
        if let Some(label) = &modal.reject_label {
            f.button(
                "cancel",
                rect(x + w - 130, y + h - 50, 100, 36),
                label,
                true,
            );
        }
        f
    }
    pub fn input(&mut self, input: Input, context: &Context<'_>) {
        let current = self.panel_context(context);
        let context = &current;
        self.release_inactive(context);
        if self.modal.is_none()
            && self.focused_control() == Some("chat:input")
            && matches!(
                input,
                Input::Key {
                    key: crate::widgets::Key::Space,
                    ..
                }
            )
        {
            self.dispatch_panel(
                "hud",
                ControlEvent::Action("ExpandChatAlias".into()),
                context,
            );
        }
        let visible = self.visible_tokens();
        if let Some(modal) = &mut self.modal {
            let answer = match &input {
                Input::Key {
                    key: crate::widgets::Key::Enter,
                    ..
                } => Some(modal.default_accept || modal.reject_label.is_none()),
                Input::Key {
                    key: crate::widgets::Key::Escape,
                    ..
                } => Some(false),
                Input::Text(text)
                    if modal.yes_by_letter && matches!(text.as_str(), "y" | "Y" | "o" | "O") =>
                {
                    Some(true)
                }
                Input::Text(text) if matches!(text.as_str(), "c" | "C" | "n" | "N") => Some(false),
                _ => None,
            };
            if let Some(accept) = answer {
                if accept || modal.reject_label.is_some() {
                    self.answer_modal(accept, context);
                }
                return;
            }
            let frame = Self::modal_frame(self.size, self.stretched, modal);
            modal.controls.sync(&frame);
            if !modal.controls.has_focus() {
                modal.controls.focus_control(
                    if modal.default_accept || modal.reject_label.is_none() {
                        "accept"
                    } else {
                        "cancel"
                    },
                );
            }
            let events = modal.controls.handle(input, context.now);
            self.sounds.extend(modal.controls.take_sounds());
            if events
                .iter()
                .any(|e| matches!(e,ControlEvent::Activate(id) if id=="accept"))
            {
                self.answer_modal(true, context);
            } else if events
                .iter()
                .any(|e| matches!(e,ControlEvent::Activate(id) if id=="cancel"))
            {
                self.answer_modal(false, context);
            }
            self.refresh(context);
            return;
        }
        let pointer = match input {
            Input::RightClick { x, y } => Some((x, y)),
            Input::PointerMove { x, y }
            | Input::PointerDown { x, y }
            | Input::PointerUp { x, y }
            | Input::Wheel { x, y, .. } => Some((x, y)),
            _ => None,
        };
        if let Some((x, y)) = pointer {
            if matches!(self.drag_payload, Some(DragPayload::Object(_))) {
                let vendor = self
                    .windows
                    .iter()
                    .rev()
                    .find(|w| {
                        visible.contains(&w.token)
                            && rect(
                                w.x,
                                w.y,
                                w.frame.screen.width as i32,
                                w.frame.screen.height as i32,
                            )
                            .contains(x, y)
                    })
                    .filter(|w| w.key == "vendor")
                    .map(|w| w.token);
                if let Some(token) = vendor {
                    self.dispatch(
                        token,
                        ControlEvent::Action("vendor-drag-over".into()),
                        context,
                    );
                    self.refresh(context);
                }
            }
        }
        if let Input::PointerUp { x, y } = input {
            let taken = std::mem::take(&mut self.taken_elsewhere);
            if let Some(payload) = self.drag_payload.take() {
                let drop = self.windows.iter().rev().find_map(|w| {
                    if taken || !visible.contains(&w.token) {
                        return None;
                    }
                    w.controls
                        .drop_event(x - w.x, y - w.y, payload.clone())
                        .map(|mut e| {
                            if let ControlEvent::Drop { id, payload, .. } = &mut e {
                                if w.key != "shortcuts"
                                    && !(w.key == "hud" && id.starts_with("shortcut:"))
                                {
                                    if let DragPayload::Shortcut { object, .. } = payload {
                                        *payload = DragPayload::Object(*object);
                                    }
                                }
                            }
                            if matches!(w.key.as_str(), "trade" | "maintenance" | "vendor") {
                                if let ControlEvent::Drop {
                                    id,
                                    payload: DragPayload::Object(object),
                                    slot,
                                } = &e
                                {
                                    if context.game.selected_object() == Some(*object) {
                                        if let Some((amount, max_amount)) =
                                            context.classic.stack_split
                                        {
                                            e = ControlEvent::DropStack {
                                                id: id.clone(),
                                                object: *object,
                                                amount,
                                                max_amount,
                                                slot: *slot,
                                            };
                                        }
                                    }
                                }
                            }
                            (w.token, e)
                        })
                });
                for w in &mut self.windows {
                    w.controls.handle(Input::Cancel, context.now);
                }
                self.capture = None;
                if let Some((token, event)) = drop {
                    self.dispatch(token, event, context);
                } else if let (false, DragPayload::Object(item)) = (taken, payload) {
                    self.requests.push(UiRequest::DragDrop {
                        item,
                        target: dereth_client_contract::view::DropTarget::World,
                    });
                }
                self.refresh(context);
                return;
            }
        }
        if matches!(
            input,
            Input::Cancel
                | Input::Key {
                    key: crate::widgets::Key::Escape,
                    ..
                }
        ) {
            self.drag_payload = None;
        }
        let target = self
            .capture
            .or_else(|| {
                self.windows
                    .iter()
                    .rev()
                    .find(|w| visible.contains(&w.token) && w.controls.popup_open())
                    .map(|w| w.token)
            })
            .or_else(|| {
                pointer.and_then(|(x, y)| {
                    self.windows
                        .iter()
                        .rev()
                        .find(|w| {
                            if !visible.contains(&w.token) {
                                return false;
                            }
                            if w.key == "hud" {
                                return w.controls.contains_control(x - w.x, y - w.y)
                                    || w.panel.claims(x - w.x, y - w.y);
                            }
                            rect(
                                w.x,
                                w.y,
                                w.frame.screen.width as i32,
                                w.frame.screen.height as i32,
                            )
                            .contains(x, y)
                        })
                        .map(|w| w.token)
                })
            })
            .or(self.focus);
        if let Some(token) = target {
            if matches!(input, Input::PointerDown { .. }) {
                self.capture = Some(token);
                self.focus = Some(token);
                self.release_inactive(context);
            }
            if matches!(input, Input::PointerUp { .. } | Input::Cancel) {
                self.capture = None;
            }
            let panel_actions = self
                .windows
                .iter_mut()
                .find(|w| w.token == token)
                .and_then(|w| {
                    w.panel
                        .input(&translate_input(input.clone(), -w.x, -w.y), context)
                });
            if let Some(actions) = panel_actions {
                self.apply(token, actions, context);
                self.refresh(context);
                return;
            }
            if let Some(w) = self.windows.iter_mut().find(|w| w.token == token) {
                let local = translate_input(input, -w.x, -w.y);
                let mut events = w.controls.handle(local.clone(), context.now);
                self.sounds.extend(w.controls.take_sounds());
                match local {
                    Input::PointerMove { x, y }
                    | Input::PointerDown { x, y }
                    | Input::PointerUp { x, y } => events.insert(
                        0,
                        ControlEvent::Pointer {
                            x,
                            y,
                            pressed: matches!(local, Input::PointerDown { .. }),
                        },
                    ),
                    Input::Key {
                        key: crate::widgets::Key::Escape,
                        ..
                    } => events.push(ControlEvent::Activate("close".into())),
                    Input::Key { .. } | Input::Text(_) => {
                        events.insert(0, ControlEvent::KeyPressed)
                    }
                    _ => {}
                }
                for event in events {
                    self.dispatch(token, event, context);
                }
            }
        }
        self.refresh(context);
    }
    pub fn screen(&mut self) -> Screen {
        let visible = self.visible_tokens();
        let mut screen = Screen {
            width: self.size.0,
            height: self.size.1,
            commands: vec![],
        };
        self.previews.clear();
        self.preview_owners.clear();
        for w in &self.windows {
            if !visible.contains(&w.token) {
                continue;
            }
            for mut command in w.controls.draw(&w.frame).commands {
                if w.key != "hud"
                    && !clip_command(
                        &mut command,
                        rect(
                            0,
                            0,
                            w.frame.screen.width as i32,
                            w.frame.screen.height as i32,
                        ),
                    )
                {
                    continue;
                }
                if let Command::Preview { index } = &mut command {
                    *index += self.previews.len();
                }
                screen.commands.push(translate_command(command, w.x, w.y));
            }
            for mut preview in w.frame.previews.clone() {
                preview.rect.x += w.x;
                preview.rect.y += w.y;
                self.previews.push(preview);
                self.preview_owners.push(w.token);
            }
        }
        self.modal_at = screen.commands.len();
        if let Some(modal) = &mut self.modal {
            let f = Self::modal_frame(self.size, self.stretched, modal);
            modal.controls.sync(&f);
            screen.commands.extend(modal.controls.draw(&f).commands);
        }
        screen
    }
}
/// Whether the game's panel `name` (as plugins name it) is something this interface has: a part
/// of its HUD (`chat`, `vitals`, `radar`, `toolbar`) or a kind of its windows (`panels`, the side
/// pages; `environment`, the windows docked under the world for a vendor, a container, a trade,
/// salvage and maintenance; `combat`, the combat and spell bars docked there; `examination`).
/// `side_vitals` and `power_bar` have none: one vitals strip here, and the power bar is part of
/// the combat bar. Its windows and parts are docked, so a panel is hidden here but never moved.
#[must_use]
pub fn retail_ui_counterpart(name: &str) -> bool {
    matches!(
        name,
        "chat"
            | "vitals"
            | "radar"
            | "toolbar"
            | "panels"
            | "environment"
            | "combat"
            | "examination"
    )
}

/// Whether hiding the game's panel `panel` hides the window `key`.
fn hides_window(panel: &str, key: &str) -> bool {
    let examine = key.starts_with("examine");
    match panel {
        "panels" => right_pane(key) && !examine,
        "examination" => examine,
        "environment" => matches!(
            key,
            "vendor" | "external-container" | "trade" | "salvage" | "maintenance"
        ),
        "combat" => matches!(key, "combat" | "spell-favorites"),
        _ => false,
    }
}

fn right_pane(id: &str) -> bool {
    !crate::panels::pregame::IDS.contains(&id)
        && !matches!(
            id,
            "hud"
                | "chat"
                | "radar"
                | "vitals"
                | "shortcuts"
                | "trade"
                | "vendor"
                | "external-container"
                | "salvage"
                | "maintenance"
                | "combat"
                | "spell-favorites"
        )
}
fn clip_command(command: &mut Command, bounds: crate::widgets::Rect) -> bool {
    match command {
        Command::Preview { .. } => {}
        Command::Fill {
            x,
            y,
            width,
            height,
            ..
        } => {
            let Some(r) = rect(*x, *y, *width as i32, *height as i32).intersect(bounds) else {
                return false;
            };
            *x = r.x;
            *y = r.y;
            *width = r.w as u32;
            *height = r.h as u32;
        }
        Command::TextBox { clip, .. }
        | Command::Invert { clip, .. }
        | Command::RichTextBox { clip, .. }
        | Command::Image { clip, .. }
        | Command::IndexedImage { clip, .. }
        | Command::Text { clip, .. }
        | Command::SpellIcon { clip, .. }
        | Command::ItemIcon { clip, .. } => {
            let prior = clip
                .map(|c| rect(c[0], c[1], c[2] - c[0], c[3] - c[1]))
                .unwrap_or(bounds);
            let Some(r) = prior.intersect(bounds) else {
                return false;
            };
            *clip = Some([r.x, r.y, r.x + r.w, r.y + r.h]);
        }
    }
    true
}
fn translate_input(input: Input, dx: i32, dy: i32) -> Input {
    match input {
        Input::RightClick { x, y } => Input::RightClick {
            x: x + dx,
            y: y + dy,
        },
        Input::PointerMove { x, y } => Input::PointerMove {
            x: x + dx,
            y: y + dy,
        },
        Input::PointerDown { x, y } => Input::PointerDown {
            x: x + dx,
            y: y + dy,
        },
        Input::PointerUp { x, y } => Input::PointerUp {
            x: x + dx,
            y: y + dy,
        },
        Input::Wheel { x, y, delta } => Input::Wheel {
            x: x + dx,
            y: y + dy,
            delta,
        },
        other => other,
    }
}
pub fn translate_command(mut c: Command, dx: i32, dy: i32) -> Command {
    let offset_clip = |clip: &mut Option<[i32; 4]>| {
        if let Some(c) = clip {
            c[0] += dx;
            c[1] += dy;
            c[2] += dx;
            c[3] += dy;
        }
    };
    match &mut c {
        Command::Preview { .. } => {}
        Command::TextBox { rect, clip, .. }
        | Command::RichTextBox { rect, clip, .. }
        | Command::Invert { rect, clip } => {
            rect[0] += dx;
            rect[1] += dy;
            offset_clip(clip);
        }
        Command::Image { x, y, clip, .. }
        | Command::IndexedImage { x, y, clip, .. }
        | Command::Text { x, y, clip, .. }
        | Command::SpellIcon { x, y, clip, .. }
        | Command::ItemIcon { x, y, clip, .. } => {
            *x += dx;
            *y += dy;
            offset_clip(clip);
        }
        Command::Fill { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
    }
    c
}

/// The windows docked under the 3D view, the width of the view.
fn bottom_window(key: &str) -> bool {
    matches!(
        key,
        "trade"
            | "vendor"
            | "external-container"
            | "salvage"
            | "maintenance"
            | "combat"
            | "spell-favorites"
    )
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;
    #[derive(Debug)]
    struct StatefulPane(u32);
    impl Panel for StatefulPane {
        fn id(&self) -> &'static str {
            "test-pane"
        }
        fn frame(&self, _: &Context<'_>) -> PanelFrame {
            let mut frame = PanelFrame::new(300, 100);
            frame.button("increment", rect(0, 0, 100, 20), self.0.to_string(), true);
            frame
        }
        fn event(&mut self, event: ControlEvent, _: &Context<'_>) -> Vec<PanelAction> {
            if matches!(event, ControlEvent::Activate(id) if id == "increment") {
                self.0 += 1;
            }
            vec![]
        }
    }
    /// Behaviour: classic.chat-resize.moves-attached-panels
    #[test]
    fn dragging_the_chat_divider_moves_attached_windows_without_reopening_them() {
        context_test(|c| {
            for name in [
                "vendor",
                "trade",
                "salvage",
                "maintenance",
                "external-container",
                "combat",
                "spell-favorites",
            ] {
                let mut desktop = Desktop::new(crate::panels::factory, (800, 600));
                desktop.open("hud", c);
                let token = desktop.open(name, c).unwrap();
                let before = desktop.windows.iter().find(|w| w.token == token).unwrap();
                let (width, height, y) = (
                    before.frame.screen.width,
                    before.frame.screen.height,
                    before.y,
                );
                let chat = desktop.layout().regions().bottom;
                desktop.input(
                    Input::PointerDown {
                        x: 50,
                        y: chat.y + 3,
                    },
                    c,
                );
                desktop.input(
                    Input::PointerMove {
                        x: 50,
                        y: chat.y - 25,
                    },
                    c,
                );
                desktop.input(
                    Input::PointerUp {
                        x: 50,
                        y: chat.y - 25,
                    },
                    c,
                );
                assert!(desktop.layout().chat_expanded, "{name}");
                let after = desktop.windows.iter().find(|w| w.token == token).unwrap();
                assert_eq!(
                    (after.frame.screen.width, after.frame.screen.height),
                    (width, height)
                );
                assert!(after.y < y, "{name}");
                assert_eq!(after.y + height as i32, desktop.layout().regions().bottom.y);
                let chat = desktop.layout().regions().bottom;
                desktop.input(
                    Input::PointerDown {
                        x: 50,
                        y: chat.y + 3,
                    },
                    c,
                );
                desktop.input(
                    Input::PointerMove {
                        x: 50,
                        y: chat.y + 30,
                    },
                    c,
                );
                desktop.input(
                    Input::PointerUp {
                        x: 50,
                        y: chat.y + 30,
                    },
                    c,
                );
                assert!(!desktop.layout().chat_expanded);
                assert_eq!(
                    desktop.windows.iter().find(|w| w.token == token).unwrap().y,
                    y
                );
            }
        });
    }
    #[test]
    fn desktops_keep_geometry_and_chat_height_across_interleaved_rebuilds() {
        context_test(|c| {
            let mut a = Desktop::new(crate::panels::factory, (800, 600));
            let mut b = Desktop::new(crate::panels::factory, (1024, 768));
            let mut wide = c.classic.clone();
            wide.option_words[0] |= 0x20_0000;
            let bc = Context {
                classic: &wide,
                ..*c
            };
            for (desktop, context) in [(&mut a, c), (&mut b, &bc)] {
                desktop.open("hud", context);
                desktop.open("options", context);
                desktop.open("trade", context);
            }
            let height = |desktop: &Desktop| {
                desktop
                    .windows
                    .iter()
                    .find(|w| w.key == "options")
                    .unwrap()
                    .frame
                    .screen
                    .height
            };
            assert_eq!((height(&a), height(&b)), (362, 650));
            let original_b = b.layout().regions();
            let chat = a.layout().regions().chat;
            a.input(
                Input::PointerDown {
                    x: 50,
                    y: chat.y + 3,
                },
                c,
            );
            a.input(
                Input::PointerMove {
                    x: 50,
                    y: chat.y - 25,
                },
                c,
            );
            // The next action uses the new geometry even though its incoming snapshot is old.
            a.apply(0, vec![PanelAction::Open("book".into())], c);
            assert!(a.layout().chat_expanded);
            assert_eq!(b.layout().regions(), original_b);
            assert_eq!((height(&a), height(&b)), (362, 650));
            let a_chat = a.layout().regions().chat;
            assert!(a
                .windows
                .iter()
                .find(|w| w.key == "hud")
                .unwrap()
                .panel
                .claims(30, a_chat.y + 12));
            assert!(!b
                .windows
                .iter()
                .find(|w| w.key == "hud")
                .unwrap()
                .panel
                .claims(30, a_chat.y + 12));
            let trade = a.windows.iter().find(|w| w.key == "trade").unwrap();
            assert_eq!(trade.y + trade.frame.screen.height as i32, a_chat.y);
            b.resize((1280, 900), &bc);
            a.close("hud", c);
            a.open("hud", c);
            a.dispatch_panel("book", ControlEvent::Tick, c);
            assert_eq!(a.layout().regions().chat, a_chat);
            assert_eq!(height(&a), 362);
            assert_eq!(height(&b), 782);
            assert!(!b.layout().chat_expanded);
            assert!(a
                .windows
                .iter()
                .find(|w| w.key == "hud")
                .unwrap()
                .panel
                .claims(30, a_chat.y + 12));
        });
    }
    #[test]
    fn opening_a_panel_passes_the_supplied_clock_to_its_constructor() {
        context_test(|context| {
            let context = Context {
                resources: &crate::resources::Resources::default(),
                layout: crate::panels::Layout::default(),
                now: dereth_primitives::LocalTime(42.0),
                ..*context
            };
            let mut desktop = Desktop::new(
                |_, now, _| {
                    assert_eq!(now, dereth_primitives::LocalTime(42.0));
                    Some(Box::new(StatefulPane(0)))
                },
                (800, 600),
            );
            assert!(desktop.open("first", &context).is_some());
        });
    }
    #[test]
    fn switching_side_panels_retains_state_and_restores_the_existing_instance() {
        context_test(|c| {
            let mut desktop = Desktop::new(|_, _, _| Some(Box::new(StatefulPane(0))), (800, 600));
            let first = desktop.open("first", c).unwrap();
            desktop.dispatch(first, ControlEvent::Activate("increment".into()), c);
            desktop.open("second", c);
            assert!(desktop.is_open("first"));
            assert!(!desktop.is_visible("first"));
            assert!(desktop.is_visible("second"));
            assert_eq!(desktop.open("first", c), Some(first));
            assert_eq!(desktop.windows.len(), 2);
            desktop.refresh(c);
            assert!(
                matches!(&desktop.windows.last().unwrap().frame.controls[0].kind, ControlKind::Button { caption } if caption == "1")
            );
            assert!(!desktop.is_visible("second"));
        });
    }
    #[test]
    fn closing_the_shown_page_closes_the_side_panel_instead_of_uncovering_an_older_page() {
        context_test(|c| {
            let mut desktop = Desktop::new(|_, _, _| Some(Box::new(StatefulPane(0))), (800, 600));
            desktop.open("first", c);
            desktop.open("second", c);
            desktop.close("second", c);
            assert!(!desktop.is_visible("first"));
            assert!(!desktop.is_open("first"));
            assert!(desktop.active_regions().0.is_empty());
        });
    }
    #[test]
    fn closing_a_spells_examination_brings_the_spellbook_back() {
        context_test(|c| {
            let mut d = Desktop::new(crate::panels::factory, (800, 600));
            let book = d.open("spellbook", c).unwrap();
            d.apply(
                book,
                vec![PanelAction::OpenSpell {
                    id: "examine-spell".into(),
                    spell: 1,
                }],
                c,
            );
            assert!(d.is_visible("examine-spell") && !d.is_visible("spellbook"));
            let token = d
                .windows
                .iter()
                .find(|w| w.key == "examine-spell")
                .unwrap()
                .token;
            d.dispatch(token, ControlEvent::Activate("close".into()), c);
            assert!(d.is_visible("spellbook"));
            assert!(!d.is_open("examine-spell"));
            // Over any other page the examination's close still closes the side panel.
            d.open("inventory", c);
            let inv = d
                .windows
                .iter()
                .find(|w| w.key == "inventory")
                .unwrap()
                .token;
            d.apply(
                inv,
                vec![PanelAction::OpenSpell {
                    id: "examine-spell".into(),
                    spell: 1,
                }],
                c,
            );
            let token = d
                .windows
                .iter()
                .find(|w| w.key == "examine-spell")
                .unwrap()
                .token;
            d.dispatch(token, ControlEvent::Activate("close".into()), c);
            assert!(d.active_regions().0.is_empty());
        });
    }
    #[test]
    fn a_toolbar_page_button_closes_its_page_when_it_is_on_show() {
        context_test(|c| {
            for id in [
                "social",
                "spellbook",
                "character-stats",
                "map",
                "options",
                "inventory",
            ] {
                let mut d = Desktop::new(crate::panels::factory, (800, 600));
                d.apply(0, vec![PanelAction::Toggle(id.into())], c);
                assert!(d.is_visible(id), "{id} opens");
                d.apply(0, vec![PanelAction::Toggle(id.into())], c);
                assert!(!d.is_visible(id), "{id} closes");
                assert!(d.active_regions().0.is_empty(), "{id}");
            }
        });
    }
    #[test]
    fn clicking_the_toolbar_button_of_the_page_on_show_closes_it() {
        context_test(|c| {
            let mut d = Desktop::new(crate::panels::factory, (800, 600));
            d.open("hud", c);
            let r = crate::panels::hud::regions(800, 600);
            let (x, y) = (r.toolbar.x + 61 + 10, r.toolbar.y + 10);
            for open in [true, false] {
                d.input(Input::PointerDown { x, y }, c);
                d.input(Input::PointerUp { x, y }, c);
                assert_eq!(d.is_visible("social"), open);
            }
        });
    }
    #[test]
    fn the_combat_bar_spans_the_3d_view_with_or_without_a_side_page() {
        context_test(|c| {
            let mut d = Desktop::new(crate::panels::factory, (800, 600));
            d.open("combat", c);
            let bar = |d: &Desktop| {
                let w = d.windows.iter().find(|w| w.key == "combat").unwrap();
                (w.x, w.y, w.frame.screen.width, w.frame.screen.height)
            };
            assert_eq!(bar(&d), (0, 435, 800, 64));
            d.open("inventory", c);
            assert_eq!(bar(&d), (0, 435, 491, 64));
            d.close("inventory", c);
            assert_eq!(bar(&d).2, 800);
            // Closing the page with Escape (its own close) widens the bar again too.
            d.open("inventory", c);
            assert_eq!(bar(&d).2, 491);
            d.input(
                Input::Key {
                    key: crate::widgets::Key::Escape,
                    shift: false,
                },
                c,
            );
            assert!(!d.is_visible("inventory"));
            assert_eq!(bar(&d).2, 800);
        });
    }
    #[test]
    fn a_side_column_notice_leaves_the_world_clickable() {
        let mut d = Desktop::new(|_, _, _| None, (800, 600));
        d.show_dialog("notice".into(), "Notice".into(), vec![], vec![]);
        assert!(
            d.pointer_over_panel(100, 100),
            "a centred dialog covers everything"
        );
        d.set_dialog_placement("notice", ModalPlacement::Hud);
        assert!(!d.pointer_over_panel(100, 100));
        assert!(d.pointer_over_panel(700, 300));
    }
    #[derive(Debug)]
    struct EditingPane;
    impl Panel for EditingPane {
        fn id(&self) -> &'static str {
            "editing-pane"
        }
        fn frame(&self, _: &Context<'_>) -> PanelFrame {
            let mut frame = PanelFrame::new(300, 100);
            frame.edit("draft", rect(0, 0, 100, 20), "draft", 100, true, true);
            frame
        }
        fn event(&mut self, event: ControlEvent, _: &Context<'_>) -> Vec<PanelAction> {
            match event {
                ControlEvent::Commit { .. } => {
                    vec![PanelAction::Host(HostAction::ConfirmBinding(true))]
                }
                ControlEvent::Activate(id) if id == "close" => {
                    vec![PanelAction::Host(HostAction::ConfirmBinding(false))]
                }
                _ => vec![],
            }
        }
    }
    #[test]
    fn hiding_retained_pane_commits_once_and_restoring_does_not_restore_edit_focus() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| Some(Box::new(EditingPane)), (800, 600));
            let first = d.open("first", c).unwrap();
            assert!(d
                .windows
                .iter_mut()
                .find(|w| w.token == first)
                .unwrap()
                .controls
                .focus_control("draft"));
            d.open("second", c);
            assert_eq!(d.host_actions, [HostAction::ConfirmBinding(true)]);
            assert!(d.is_open("first"));
            assert!(!d.is_visible("first"));
            d.refresh(c);
            assert_eq!(d.host_actions.len(), 1);
            d.open("first", c);
            assert!(!d.editing());
        });
    }
    #[test]
    fn visual_teardown_commits_before_removal_without_user_close_action() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| Some(Box::new(EditingPane)), (800, 600));
            let token = d.open("first", c).unwrap();
            assert!(d
                .windows
                .iter_mut()
                .find(|w| w.token == token)
                .unwrap()
                .controls
                .focus_control("draft"));
            d.remove_visual("first", c);
            assert_eq!(d.host_actions, [HostAction::ConfirmBinding(true)]);
            assert!(!d.is_open("first"));
            assert_eq!(d.focus, None);
        });
    }
    #[test]
    fn service_ground_teardown_precedes_peace_without_external_use() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| Some(Box::new(StatefulPane(0))), (800, 600));
            d.open("external-container", c);
            d.open("salvage", c);
            assert_eq!(
                d.host_actions,
                [HostAction::CloseGroundForced, HostAction::CombatMode(1)]
            );
            assert!(d.requests.is_empty());
            assert!(!d.is_open("external-container"));
        });
    }
    #[derive(Debug)]
    struct World;
    impl GameView for World {}
    #[test]
    fn the_topmost_window_under_the_pointer_says_what_its_control_does() {
        context_test(|c| {
            let mut desktop = Desktop::new(crate::panels::factory, (800, 600));
            desktop.open("hud", c);
            desktop.tick(c);
            let frame = crate::panels::hud::make("hud").unwrap().frame(c);
            let help = &frame
                .controls
                .iter()
                .find(|c| c.id == "vitals:help")
                .unwrap()
                .rect;
            let hover = desktop.hover_at(help.x + 1, help.y + 1, c).unwrap();
            assert_eq!(hover.name, "Click here for help");
            desktop.show_dialog("test".into(), "A question".into(), vec![], vec![]);
            assert_eq!(desktop.hover_at(help.x + 1, help.y + 1, c), None);
        });
    }
    fn context_test(f: impl FnOnce(&Context<'_>)) {
        let game = World;
        let pregame = PregameView::default();
        let keyboard = KeyboardState::default();
        let settings = ClassicSettings::default();
        let classic = ClassicState::default();
        f(&Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: &game,
            pregame: &pregame,
            keyboard: &keyboard,
            settings: &settings,
            map_teleport_allowed: false,
            classic: &classic,
        });
    }
    /// A game view of a world with what `features` says.
    #[derive(Debug)]
    struct Lacking(dereth_client_contract::EraView);
    impl GameView for Lacking {
        fn era(&self) -> Option<&dereth_client_contract::EraView> {
            Some(&self.0)
        }
    }
    fn lacking(names: &[&str]) -> Lacking {
        let mut era = dereth_client_contract::EraView {
            era: dereth_primitives::era::EraId::Eor,
            era_announced: true,
            ..Default::default()
        };
        for name in names {
            era.announced_features.set(name, false);
        }
        Lacking(era)
    }
    /// Behaviour: presentation.era.every-interface-refuses-what-the-world-lacks
    /// A panel of a system the world lacks stays shut through the one place that opens panels:
    /// asked directly, by a toggle as a key asks, and by the object a server notice opens it on.
    /// One open as the system goes closes.
    #[test]
    fn a_panel_of_a_system_the_world_lacks_stays_shut_whatever_asks() {
        let game = lacking(&["trade", "housing", "chess", "tinkering", "titles"]);
        context_test(|base| {
            let c = Context {
                game: &game,
                ..*base
            };
            let mut d = Desktop::new(|_, _, _| Some(Box::new(StatefulPane(0))), (800, 600));
            for id in [
                "trade",
                "house",
                "maintenance",
                "game-center",
                "salvage",
                "titles",
            ] {
                assert_eq!(d.open(id, &c), None, "{id}");
                d.apply(0, vec![PanelAction::Toggle(id.into())], &c);
                d.open_object(id, dereth_primitives::ObjectId(5), &c);
                assert!(!d.is_open(id), "{id}");
            }
            assert!(d.host_actions.is_empty(), "a refused window does nothing");
            assert!(d.open("inventory", &c).is_some());
        });
    }
    /// Behaviour: presentation.era.every-interface-refuses-what-the-world-lacks
    #[test]
    fn a_panel_closes_when_the_world_comes_to_lack_its_system() {
        let lacks = lacking(&["contracts"]);
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| Some(Box::new(StatefulPane(0))), (800, 600));
            d.open("contracts", c);
            d.close_what_the_world_lacks(c);
            assert!(d.is_open("contracts"), "the world has them");
            let c = Context { game: &lacks, ..*c };
            d.close_what_the_world_lacks(&c);
            assert!(!d.is_open("contracts"));
        });
    }
    /// The windows of a panel a plugin hides are neither drawn nor take the pointer, open still:
    /// the side pages for `panels`, the windows docked for a vendor and the like for
    /// `environment`; the panels this interface has nothing like hide nothing; let go, they are
    /// back.
    #[test]
    fn the_windows_of_a_panel_a_plugin_hides_are_neither_drawn_nor_hit_and_come_back() {
        context_test(|c| {
            let mut d = Desktop::new(crate::panels::factory, (800, 600));
            d.open("hud", c);
            d.open("inventory", c);
            d.open("vendor", c);
            assert!(d.is_visible("inventory") && d.is_visible("vendor"));
            d.set_retail_hidden(["panels".to_owned()].into());
            assert!(!d.is_visible("inventory"), "a side page is hidden");
            assert!(d.is_open("inventory"), "and open still");
            assert!(d.is_visible("vendor") && d.is_visible("hud"));
            d.set_retail_hidden(["environment".to_owned()].into());
            assert!(!d.is_visible("vendor") && d.is_visible("inventory"));
            d.set_retail_hidden(["side_vitals".to_owned(), "power_bar".to_owned()].into());
            assert!(d.is_visible("vendor") && d.is_visible("inventory"));
            assert!(!retail_ui_counterpart("side_vitals") && !retail_ui_counterpart("power_bar"));
            d.set_retail_hidden(Default::default());
            assert!(d.is_visible("inventory") && d.is_visible("vendor"), "back");
        });
    }

    /// A place on the map page's map is on screen where the map shows it; a place off the map's
    /// picture, and any place while no window shows the map, is nowhere.
    #[test]
    fn a_place_off_the_map_s_picture_is_nowhere_on_it() {
        context_test(|c| {
            let mut d = Desktop::new(crate::panels::factory, (800, 600));
            assert_eq!(d.map_point(None, 0.0, 0.0), None, "no map shown");
            d.open("hud", c);
            d.open("map", c);
            let (ox, oy) = d.map_origin().expect("the map shows");
            let middle = d.map_point(None, 0.0, 0.0).expect("the middle of the map");
            assert!(crate::panels::services::world::on_map((
                middle.0 - ox,
                middle.1 - oy
            )));
            assert_eq!(d.map_point(None, 250.0, 0.0), None, "far north of the map");
            assert_eq!(d.map_point(None, 0.0, -250.0), None, "far west of it");
        });
    }

    #[test]
    fn replacing_a_visible_dialog_answers_only_the_latest_context_and_keeps_queue() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| None, (800, 600));
            let answer = |n| vec![PanelAction::Host(HostAction::CombatMode(n))];
            d.show_dialog("server".into(), "First".into(), answer(1), answer(2));
            d.show_dialog("next".into(), "Next".into(), answer(4), vec![]);
            d.show_dialog("server".into(), "Replaced".into(), answer(8), answer(9));
            assert_eq!(d.modal.as_ref().unwrap().text, "Replaced");
            d.answer_modal(false, c);
            assert_eq!(d.host_actions, vec![HostAction::CombatMode(9)]);
            assert_eq!(d.modal.as_ref().unwrap().id, "next");
            d.dismiss_dialog("next");
            assert!(!d.modal_open());
            assert_eq!(d.host_actions.len(), 1);
        });
    }
    #[test]
    fn enter_uses_dialog_default_and_single_button_popup_acknowledges() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| None, (800, 600));
            let answer = |yes| vec![PanelAction::Host(HostAction::ConfirmBinding(yes))];
            d.show_dialog(
                "confirm".into(),
                "Question".into(),
                answer(true),
                answer(false),
            );
            d.input(
                Input::Key {
                    key: crate::widgets::Key::Enter,
                    shift: false,
                },
                c,
            );
            assert_eq!(d.host_actions, vec![HostAction::ConfirmBinding(false)]);
            d.show_dialog("popup".into(), "Information".into(), answer(true), vec![]);
            d.set_dialog_labels("popup", "OK".into(), None);
            d.input(
                Input::Key {
                    key: crate::widgets::Key::Enter,
                    shift: false,
                },
                c,
            );
            assert_eq!(
                d.host_actions.last(),
                Some(&HostAction::ConfirmBinding(true))
            );
        });
    }
    #[test]
    fn window_teardown_cancels_unanswered_dialogs_without_sending_refusals() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| None, (800, 600));
            d.show_dialog(
                "pending".into(),
                "Question".into(),
                vec![],
                vec![PanelAction::Host(HostAction::ConfirmBinding(false))],
            );
            d.close_all(c);
            assert!(d.host_actions.is_empty());
            assert!(!d.modal_open());
        });
    }
    #[test]
    fn fixed_pregame_modal_placement_survives_window_resize_and_queueing() {
        let mut d = Desktop::new(|_, _, _| None, (1024, 768));
        d.show_dialog("login".into(), "Login".into(), vec![], vec![]);
        d.show_dialog("create".into(), "Create".into(), vec![], vec![]);
        d.set_dialog_placement("login", ModalPlacement::for_panel("login").unwrap());
        d.set_dialog_placement(
            "create",
            ModalPlacement::for_panel("create-skills").unwrap(),
        );
        let frame = Desktop::modal_frame(d.size, false, d.modal.as_ref().unwrap());
        assert!(
            matches!(&frame.screen.commands[0], Command::Image { did, x:199, y:250, width:403, height:253, tile:false, .. } if did == "06000523")
        );
        let r = d.modal_button_rect(true).unwrap();
        assert_eq!((r.x, r.y), (229, 453));
        d.dismiss_dialog("login");
        let r = d.modal_button_rect(false).unwrap();
        assert_eq!((r.x, r.y), (628, 377));
        assert_eq!(
            ModalPlacement::for_panel("keyboard"),
            Some(ModalPlacement::Fixed { x: 199, y: 250 })
        );
        assert_eq!(ModalPlacement::for_panel("skills"), None);
    }
    #[test]
    fn modal_hotkeys_use_button_presence_and_explicit_default_independent_of_focus() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| None, (800, 600));
            let choice = |yes| vec![PanelAction::Host(HostAction::ConfirmBinding(yes))];
            for (key, expected) in [("y", true), ("O", true), ("c", false), ("N", false)] {
                d.show_dialog(
                    "choice".into(),
                    "Question".into(),
                    choice(true),
                    choice(false),
                );
                d.input(Input::Text(key.into()), c);
                assert_eq!(
                    d.host_actions.pop(),
                    Some(HostAction::ConfirmBinding(expected))
                );
                assert!(!d.modal_open());
            }
            d.show_dialog(
                "creation".into(),
                "Continue?".into(),
                choice(true),
                choice(false),
            );
            d.set_dialog_default(
                "creation",
                Desktop::pregame_dialog_default("create-attributes").unwrap(),
            );
            d.input(
                Input::Key {
                    key: crate::widgets::Key::Enter,
                    shift: false,
                },
                c,
            );
            assert_eq!(d.host_actions.pop(), Some(HostAction::ConfirmBinding(true)));
            d.show_dialog(
                "info".into(),
                "Information".into(),
                choice(true),
                choice(false),
            );
            d.set_dialog_labels("info", "OK".into(), None);
            d.input(
                Input::Key {
                    key: crate::widgets::Key::Escape,
                    shift: false,
                },
                c,
            );
            d.input(Input::Text("n".into()), c);
            assert!(d.modal_open());
            assert!(d.host_actions.is_empty());
            d.input(Input::Text("o".into()), c);
            assert_eq!(d.host_actions.pop(), Some(HostAction::ConfirmBinding(true)));
            assert_eq!(Desktop::pregame_dialog_default("keyboard"), Some(true));
            assert_eq!(Desktop::pregame_dialog_default("login"), Some(false));
        });
    }
    #[test]
    fn a_box_whose_yes_takes_no_letter_is_said_yes_to_only_by_its_accept_button() {
        context_test(|c| {
            let mut d = Desktop::new(|_, _, _| None, (800, 600));
            let choice = |yes| vec![PanelAction::Host(HostAction::ConfirmBinding(yes))];
            d.show_dialog("ask".into(), "Allow?".into(), choice(true), choice(false));
            d.set_dialog_default("ask", false);
            d.set_dialog_yes_by_letter("ask", false);
            for letter in ["y", "Y", "o", "O"] {
                d.input(Input::Text(letter.into()), c);
            }
            assert!(d.modal_open(), "no letter says yes");
            assert!(d.host_actions.is_empty());
            d.input(
                Input::Key {
                    key: crate::widgets::Key::Enter,
                    shift: false,
                },
                c,
            );
            assert_eq!(
                d.host_actions.pop(),
                Some(HostAction::ConfirmBinding(false)),
                "Enter is its No"
            );
            d.show_dialog("ask".into(), "Allow?".into(), choice(true), choice(false));
            d.set_dialog_yes_by_letter("ask", false);
            d.input(Input::Text("n".into()), c);
            assert_eq!(
                d.host_actions.pop(),
                Some(HostAction::ConfirmBinding(false)),
                "a letter still says no"
            );
        });
    }
}

#[cfg(test)]
#[path = "desktop/vendor_tests.rs"]
mod vendor_tests;
