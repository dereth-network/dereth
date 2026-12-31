//! The classic front end: everything the shared runtime's frame hands the classic interface, and
//! the state it keeps across frames. It reaches the game through the front-end context alone: it
//! reads the model, and asks for everything it wants done.
use crate::dialogs::{ClassicDialogs, Presenter};
use crate::int::u32_from;
use crate::{desktop::Desktop, panels::*, renderer::Canvas, widgets::Input, Screen};
use dereth_client_contract::requests::Outbox;
use dereth_client_runtime::{hud::HudPanels, present::Presentation, shell::Shell};
use dereth_primitives::num::to_i32_f64;

/// The line a character reads on entering the world.
const WELCOME: &str = "Welcome to Asheron's Call";

/// Adds the welcome to the chat log, once, when one is due.
fn deliver_welcome(due: &mut bool, chat: &mut Vec<(u32, String)>) {
    if std::mem::take(due) {
        chat.push((0, WELCOME.to_owned()));
    }
}

/// The front-end context the shared runtime hands the classic interface at each step.
pub type Cx<'a, S> = dereth_client_runtime::ui_context::UiContext<'a, S>;

/// The lines the HUD model offers the classic interface's receivers: the transient line the
/// game view shows, the game window's status lines and the abuse-log answer.
#[derive(Debug, Default)]
pub struct ClassicHudPanels {
    pub abuse: Option<u32>,
    /// Lines of the default text type, as they reach the chat. A game's status line is one.
    pub default_lines: Vec<String>,
    pub transient: Vec<(String, dereth_client_contract::feedback::Feedback)>,
}
impl HudPanels for ClassicHudPanels {
    fn spew_offer(
        &mut self,
        ty: u8,
        body: &str,
        feedback: dereth_client_contract::feedback::Feedback,
    ) -> bool {
        if ty == 0 {
            self.default_lines.push(body.into());
        }
        if ty != 0x1a || feedback.kind == dereth_client_contract::feedback::FeedbackKind::Ordinary {
            return false;
        }
        self.transient.push((body.into(), feedback));
        true
    }
    fn spew_trace(&self) -> (bool, usize, u64) {
        (false, 0, 0)
    }
    fn spew_clear_pending(&mut self) {
        self.transient.clear();
    }
    fn abuse_response(&mut self, code: u32) {
        self.abuse = Some(code);
    }
}

/// A HUD slot with the classic receivers beside the model: the slot of any shell that runs the
/// classic interface.
pub trait ClassicHudSlot: dereth_client_runtime::hud::HudSlot {
    /// The classic receivers.
    fn classic_panels(&mut self) -> &mut ClassicHudPanels;
}

/// A shell that can run the classic interface.
pub trait Host: Shell<Hud: ClassicHudSlot> {}
impl<T: Shell<Hud: ClassicHudSlot>> Host for T {}

/// The host's clipboard, as the classic text fields reach it.
pub trait Clipboard {
    /// The text on offer, if any.
    fn get(&mut self) -> Option<String>;
    /// Put `text` on offer.
    fn set(&mut self, text: &str);
}

pub struct ClassicUi {
    pub quit_requested: bool,
    /// What the control under the pointer says of itself, read each frame.
    hovered_control: Option<crate::panels::Hover>,
    encumbrance: crate::world_overlay::EncumbranceNotice,
    game_status_area: bool,
    /// Which kinds of message the chat window shows: the main chat window's filter, which the
    /// Chat Options page sets.
    chat_filter: u64,
    examine_seen: Option<(ObjectId, u64)>,
    examine_open: Option<ObjectId>,
    stretch_saved: Option<u32>,
    target_commands: Vec<crate::Command>,
    leave_target_after_click: bool,
    /// Where and when the last left press in the world landed, to tell a double click.
    world_press: Option<(i32, i32, dereth_primitives::LocalTime)>,
    /// Where the left button went down over the world while it is held, to start a drag.
    world_held: Option<(i32, i32)>,
    /// Movement held by the right button while right-click mouse look is off.
    steering: crate::steering::Steering,
    /// The spells the character knows, and how many spell-learned messages had arrived, as of
    /// the last frame: a new one opens the spellbook on the spell.
    known_spells: Option<std::collections::BTreeSet<u32>>,
    spells_added_seen: u64,
    /// The last book opening the server made, so each new one opens the book window once.
    book_opening: Option<u64>,
    house_profile_seen: u64,
    /// Where the portal-space swirl is drawn this frame, while the player travels.
    portal_rect: Option<crate::widgets::Rect>,
    minigame_lines_seen: u64,
    game_info: String,
    overlay: crate::world_overlay::OverlayState,
    flash_notices: Vec<Option<ObjectId>>,
    game_visible: bool,
    resolution_prompt: Option<dereth_client_contract::resolution::ResolutionPrompt>,
    resolution_completion: u64,
    cursor_commands: Vec<crate::Command>,
    /// The pointer the window system shows this frame; `None` hides it (the mouse is looking
    /// around, or a dragged icon is drawn in its place).
    system_pointer: Option<crate::cursor::SystemPointer>,
    selection_asks: dereth_client_runtime::ui_context::SelectionAsks,
    options_seen: Option<u32>,
    dialogs: ClassicDialogs,
    panel_events: Vec<(String, ControlEvent)>,
    preview_click: Option<(u64, i32, i32, dereth_primitives::LocalTime)>,
    preview_held: Option<(u64, Preview, i32, i32)>,
    settings_host: Option<crate::settings_host::SettingsHost>,
    /// The field of view the options page shows before it is applied, and the stored one it
    /// stands in for.
    field_of_view_preview: Option<(f32, f32)>,
    /// The settings in force the page last read ([`character_settings::changes`]).
    ///
    /// [`character_settings::changes`]: dereth_client_contract::options::character_settings::changes
    character_settings_changes: u32,
    /// The classic key map as the host last handed it over.
    classic_keys: crate::keystore::ClassicKeys,
    ui_actions: Vec<String>,
    /// A tell to begin in the chat entry on the next refresh.
    pending_tell: Option<String>,
    pending_chat_entry: Option<dereth_client_contract::chat::entry::EntryUpdate>,
    pub initial_panel: String,
    bindings: Option<crate::keybindings::KeyBindings>,
    previews: crate::previews::Previews,
    /// The character sheet's augmentation and luminance section, over the world's string tables.
    augmentation_sheet: hud::AugmentationSheet,
    actions: Vec<dereth_client_contract::actions::Action>,
    pending_split: Option<(u64, u32, u32)>,
    pending_social: Option<(u64, u8)>,
    social_pick: bool,
    callbacks: Vec<(u64, ControlEvent)>,
    panel_actions: Vec<PanelAction>,
    close_panels: Vec<String>,
    /// The game's pages plugins asked to open (true) or close, by panel, carried out as the
    /// player's own open and close are.
    page_requests: Vec<(String, bool)>,
    pending_size: Option<(u32, u32)>,
    /// The requests no step of the classic interface took, for the runtime's own owners.
    pub outbox: Outbox,
    /// The last real pointer sample, which the inverted mouse look reflects against.
    last_pointer: Option<(f64, f64)>,
    /// Where the pointer is, in window pixels.
    pointer: (i32, i32),
    shift: bool,
    ctrl: bool,
    alt: bool,
    /// The presses on the map page's map since the plugins were last told.
    map_clicks: Vec<dereth_client_contract::panels::map::MapClick>,
    /// The keys held down, so a repeated press is told from a new one.
    held_keys: std::collections::BTreeSet<u16>,
    /// Wheel movement not yet a whole step.
    wheel: f64,
    pub desktop: Desktop,
    pub keyboard: KeyboardState,
    pub settings: ClassicSettings,
    pub classic: ClassicState,
    pub inputs: Vec<Input>,
    pub resources: crate::resources::Resources,
    pub paths: crate::art::ClassicPaths,
    canvas: Option<Canvas>,
    /// The map page's drawn land, as the canvas was last handed it.
    drawn_land: Option<std::sync::Arc<dereth_scene::world_map::Pixels>>,
    screen: Screen,
    last_in_world: bool,
    /// A character has just entered the world and has yet to be welcomed.
    welcome_due: bool,
    /// When Configure Keyboard asked to leave the world for the key page, until the world is
    /// left.
    keyboard_on_leaving: Option<f64>,
    /// The ending reason the message box's text was last made from.
    disconnect_seen: Option<(
        String,
        Option<dereth_client_contract::pregame::DisconnectNotice>,
    )>,
    pub errors: Vec<String>,
}

/// How long after Configure Keyboard a leaving of the world still opens the key page, in
/// seconds: longer than a logging-out character takes to leave.
const KEYBOARD_ON_LEAVING_WAIT: f64 = 60.0;
/// The interface's `items` with what is drawn among them from elsewhere, bottom to top: `under`,
/// the items before the modal box (`at`), `between`, the items from the modal box to the pointer
/// (`pointer`), `over`, and the pointer's items.
#[must_use]
pub fn stack_overlay(
    items: &[dereth_client_contract::overlay::OverlayItem],
    at: Option<usize>,
    pointer: Option<usize>,
    under: &[dereth_client_contract::overlay::OverlayItem],
    between: &[dereth_client_contract::overlay::OverlayItem],
    over: &[dereth_client_contract::overlay::OverlayItem],
) -> Vec<dereth_client_contract::overlay::OverlayItem> {
    let at = at.unwrap_or(items.len()).min(items.len());
    let pointer = pointer.unwrap_or(items.len()).clamp(at, items.len());
    let mut all = Vec::with_capacity(under.len() + items.len() + between.len() + over.len());
    all.extend_from_slice(under);
    all.extend_from_slice(&items[..at]);
    all.extend_from_slice(between);
    all.extend_from_slice(&items[at..pointer]);
    all.extend_from_slice(over);
    all.extend_from_slice(&items[pointer..]);
    all
}

impl std::fmt::Debug for ClassicUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClassicUi")
            .field("quit_requested", &self.quit_requested)
            .field("initial_panel", &self.initial_panel)
            .field("last_in_world", &self.last_in_world)
            .field("errors", &self.errors)
            .finish_non_exhaustive()
    }
}
impl ClassicUi {
    pub fn new(
        resources: crate::resources::Resources,
        paths: crate::art::ClassicPaths,
        factory: fn(
            &str,
            dereth_primitives::LocalTime,
            &crate::resources::Resources,
        ) -> Option<Box<dyn Panel>>,
        size: (u32, u32),
    ) -> Self {
        let previews = crate::previews::Previews::default();
        Self {
            quit_requested: false,
            hovered_control: None,
            encumbrance: Default::default(),
            game_status_area: false,
            chat_filter: dereth_client_contract::options::sheet::MAIN_WINDOW_DEFAULT_FILTER,
            examine_seen: None,
            examine_open: None,
            stretch_saved: None,
            target_commands: Vec::new(),
            leave_target_after_click: false,
            world_press: None,
            world_held: None,
            steering: Default::default(),
            known_spells: None,
            spells_added_seen: 0,
            book_opening: None,
            house_profile_seen: 0,
            portal_rect: None,
            minigame_lines_seen: 0,
            game_info: String::new(),
            overlay: Default::default(),
            flash_notices: vec![],
            game_visible: false,
            resolution_prompt: None,
            resolution_completion: 0,
            cursor_commands: vec![],
            system_pointer: None,
            selection_asks: Default::default(),
            options_seen: None,
            dialogs: Default::default(),
            panel_events: vec![],
            preview_click: None,
            preview_held: None,
            settings_host: None,
            field_of_view_preview: None,
            character_settings_changes:
                dereth_client_contract::options::character_settings::changes(),
            classic_keys: crate::keystore::ClassicKeys::default(),
            ui_actions: vec![],
            pending_tell: None,
            pending_chat_entry: None,
            initial_panel: "login".into(),
            bindings: None,
            previews,
            augmentation_sheet: hud::AugmentationSheet::default(),
            actions: vec![],
            pending_split: None,
            pending_social: None,
            social_pick: false,
            callbacks: vec![],
            panel_actions: vec![],
            close_panels: vec![],
            page_requests: vec![],
            pending_size: None,
            outbox: Outbox::default(),
            last_pointer: None,
            pointer: (0, 0),
            shift: false,
            ctrl: false,
            alt: false,
            map_clicks: Vec::new(),
            held_keys: std::collections::BTreeSet::new(),
            wheel: 0.0,
            desktop: Desktop::new(factory, size),
            keyboard: KeyboardState::default(),
            settings: ClassicSettings::default(),
            classic: ClassicState::default(),
            inputs: vec![],
            resources,
            paths,
            canvas: None,
            drawn_land: None,
            screen: Screen {
                width: size.0,
                height: size.1,
                commands: vec![],
            },
            last_in_world: false,
            welcome_due: false,
            keyboard_on_leaving: None,
            disconnect_seen: None,
            errors: vec![],
        }
    }
    fn present_feedback(
        &mut self,
        text: &str,
        feedback: dereth_client_contract::feedback::Feedback,
        now: f64,
    ) -> Option<UiRequest> {
        let warning = feedback.severity == Some(crate::panels::FeedbackSeverity::Warning);
        (self.overlay.message(text, false, warning, now) && self.settings.interface).then_some(
            UiRequest::PlaySound {
                file: DataId(0x2000004b),
                sound_type: 0x6e,
            },
        )
    }

    /// Insert panel feedback through the shared scroll with its operation meaning.
    fn local_feedback<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        text: String,
        severity: crate::panels::FeedbackSeverity,
    ) {
        cx.add_feedback_line(
            &text,
            0x1a,
            dereth_client_contract::feedback::Feedback::local(severity),
        );
    }
    /// Whether the classic interface shows the world now.
    #[must_use]
    pub fn in_gameplay(&self) -> bool {
        self.last_in_world
    }
    fn chat_recall(&mut self) -> bool {
        if self
            .desktop
            .focused_control()
            .is_some_and(|id| id == "chat:input" || id == "input")
        {
            self.ui_actions.push("RecallLastMessage".into());
            true
        } else {
            false
        }
    }
    /// Bring the classic settings into effect: once, after start-up, when sound is available.
    pub fn initialize_settings<S: Host>(&mut self, cx: &mut Cx<'_, S>) -> Result<(), String> {
        if let Some(mut host) = self.settings_host.take() {
            let result = host.initialize(cx);
            self.settings = host.snapshot();
            self.settings_host = Some(host);
            cx.queue(Vec::new(), result?);
        }
        Ok(())
    }
    /// The settings that follow the frame: the status area, the screen-size choice under way, the
    /// field of view, and whether the game is full screen now.
    fn sync_settings<S: Host>(&mut self, cx: &mut Cx<'_, S>) -> Result<(), String> {
        // A body can arrive after the interface opens, including on a later world entry.
        // Classic already transforms vertical mouse motion before the shared camera sees it.
        if cx.scene().is_some_and(|scene| {
            scene
                .character()
                .is_some_and(|body| body.camera.prefs.invert_y)
        }) {
            cx.apply_interface_overrides(
                dereth_client_runtime::ui_context::InterfaceOverrides::ClassicInput,
            );
        }
        // Other settings are in force: a character's own, or everyone's again.
        let changes = dereth_client_contract::options::character_settings::changes();
        if self.character_settings_changes != changes {
            self.character_settings_changes = changes;
            self.shown_again();
        }
        let stretched = crate::keyboard_runtime::stretch_ui();
        let height = cx.present().size().1.saturating_sub(118);
        self.game_status_area = stretched && height >= 413;
        if let Some(mut host) = self.settings_host.take() {
            if let Some(done) = cx
                .resolution_completion()
                .filter(|d| d.serial != self.resolution_completion)
            {
                self.resolution_completion = done.serial;
                host.resolution_readback(done.size, done.save);
                self.settings.resolution = host.snapshot().resolution;
            }
            let result = host.sync(cx);
            self.settings = host.snapshot();
            self.settings_host = Some(host);
            result?;
        }
        // The options Client page shows whether the game is full screen now (Alt+Enter too); out
        // of the world, where the screens are always windowed, it shows the saved choice the
        // world will follow.
        self.settings.full_screen = if self.last_in_world {
            cx.full_screen()
        } else {
            cx.config().display.full_screen
        };
        if self.last_in_world {
            let r = self.desktop.game_rect();
            let window = cx.present().size();
            let setting = self.field_of_view_setting();
            if let Some(fov) = classic_field_of_view(window, (r.w, r.h), setting) {
                cx.apply_interface_overrides(
                    dereth_client_runtime::ui_context::InterfaceOverrides::ClassicViewport(fov),
                );
            }
        }
        Ok(())
    }
    /// The player's field of view, in degrees: what the options page shows while it is being
    /// changed, else the stored setting. A setting stored since (typed in the chat) ends the page's.
    fn field_of_view_setting(&mut self) -> f32 {
        let stored = stored_field_of_view();
        self.field_of_view_preview = self
            .field_of_view_preview
            .filter(|(_, over)| over.to_bits() == stored.to_bits());
        self.field_of_view_preview
            .map_or(stored, |(shown, _)| shown)
    }
    /// Draw the current prompt without owning its clock or rollback.
    pub fn project_resolution(
        &mut self,
        prompt: Option<dereth_client_contract::resolution::ResolutionPrompt>,
    ) {
        use dereth_client_contract::resolution::{ResolutionAction, ResolutionPromptKind};
        if self.resolution_prompt == prompt {
            return;
        }
        self.desktop.dismiss_dialog("resolution");
        self.resolution_prompt = prompt;
        let Some(p) = prompt else {
            return;
        };
        let text = match p.kind {
            ResolutionPromptKind::OfferTest => "Test new screen size first, for 15 seconds?",
            ResolutionPromptKind::Accept => "Accept this setting?",
            ResolutionPromptKind::ApplyFailed => "Unable to change screen size!",
            ResolutionPromptKind::RevertFailed => "Unable to restore the previous screen size!",
            ResolutionPromptKind::Reset => "Resolution Reset",
        };
        let question = matches!(
            p.kind,
            ResolutionPromptKind::OfferTest | ResolutionPromptKind::Accept
        );
        let action = |yes| {
            PanelAction::Game(UiRequest::Resolution(if question {
                ResolutionAction::Answer {
                    token: p.token,
                    yes,
                }
            } else {
                ResolutionAction::Dismiss { token: p.token }
            }))
        };
        self.desktop.show_dialog(
            "resolution".into(),
            text.into(),
            vec![action(true)],
            if question {
                vec![action(false)]
            } else {
                vec![]
            },
        );
        if !question {
            self.desktop
                .set_dialog_labels("resolution", "OK".into(), None);
        }
    }
    /// Complete an earlier pointer focus change before the next keyboard message is mapped.
    pub fn prepare_host_input<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        event: &dereth_input::host::HostEvent,
    ) {
        if matches!(event, dereth_input::host::HostEvent::KeyboardInput { .. })
            && self
                .inputs
                .iter()
                .any(|input| matches!(input, Input::PointerDown { .. } | Input::PointerUp { .. }))
        {
            self.process_inputs(
                cx,
                dereth_primitives::LocalTime(cx.now()),
                cx.pregame().in_world,
            );
        }
    }

    /// The window's device events this frame, as the classic interface takes them: keys through
    /// its key map and its text fields, the pointer and buttons to its windows and the world.
    /// Lifecycle events are the shell's; a lost focus releases what was held.
    pub fn window_input<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        events: &[dereth_input::host::HostEvent],
        clipboard: &mut dyn Clipboard,
    ) {
        use dereth_input::host::HostEvent;
        use dereth_input::keys::MouseButton;
        for event in events {
            self.prepare_host_input(cx, event);
            let first_input = self.inputs.len();
            let input = match event {
                HostEvent::Focused(on) => {
                    if !on {
                        self.keyboard_focus_lost(cx);
                        cx.mouse_look_button(false);
                    }
                    (!on).then_some(Input::Cancel)
                }
                HostEvent::CursorMoved { x, y } => {
                    // While the mouse looks around, its movement turns the camera and the pointer
                    // stays where it was.
                    let looking = cx.mouse_look();
                    crate::keyboard_runtime::cursor_moved(cx, &mut self.last_pointer, *x, *y);
                    if looking {
                        None
                    } else {
                        self.pointer = (to_i32_f64(*x), to_i32_f64(*y));
                        Some(Input::PointerMove {
                            x: self.pointer.0,
                            y: self.pointer.1,
                        })
                    }
                }
                HostEvent::MouseInput {
                    button: MouseButton::Right,
                    pressed,
                } => self.right_button(cx, *pressed, self.pointer.0, self.pointer.1),
                HostEvent::MouseInput {
                    button: MouseButton::Left,
                    pressed,
                } => Some(if *pressed {
                    Input::PointerDown {
                        x: self.pointer.0,
                        y: self.pointer.1,
                    }
                } else {
                    Input::PointerUp {
                        x: self.pointer.0,
                        y: self.pointer.1,
                    }
                }),
                HostEvent::MouseWheel { notches } => {
                    self.wheel -= f64::from(*notches);
                    let delta = to_i32_f64(self.wheel.trunc());
                    self.wheel -= f64::from(delta);
                    Some(Input::Wheel {
                        x: self.pointer.0,
                        y: self.pointer.1,
                        delta,
                    })
                }
                HostEvent::ModifiersChanged { alt } => {
                    self.alt = *alt;
                    None
                }
                HostEvent::KeyboardInput { key, pressed, text } => {
                    self.key_input(cx, key.virtual_key, *pressed, text.as_deref(), clipboard)
                }
                _ => None,
            };
            if let Some(input) = input {
                self.inputs.push(input);
            }
            self.finish_chat_keyboard(cx, first_input);
        }
    }
    /// The mouse moved while the host holds the pointer for a camera drag, and the camera's
    /// pointer is now at `(x, y)`: the camera turns as it does for the pointer's own movement,
    /// and the interface's pointer stays where it is.
    pub fn camera_pointer<S: Host>(&mut self, cx: &mut Cx<'_, S>, x: f64, y: f64) {
        crate::keyboard_runtime::cursor_moved(cx, &mut self.last_pointer, x, y);
    }
    /// Chat keyboard edits complete before the next host key is classified.
    /// Other device inputs and window requests keep their usual frame queue.
    fn finish_chat_keyboard<S: Host>(&mut self, cx: &mut Cx<'_, S>, first_input: usize) {
        let now = dereth_primitives::LocalTime(cx.now());
        let mut retained = Vec::new();
        for action in std::mem::take(&mut self.ui_actions) {
            if matches!(
                action.as_str(),
                "Reply"
                    | "MonarchReply"
                    | "PatronReply"
                    | "TellSelected"
                    | "RecallLastMessage"
                    | "PreviousMessage"
                    | "NextMessage"
                    | "IssueSlashCommand"
                    | "START_COMMAND"
                    | "EnterChat"
                    | "ChatMode"
                    | "Chat"
                    | "EnterChatMode"
                    | "ToggleChatEntry"
            ) {
                let view = cx.hud().view(cx.objects());
                let context = Context {
                    resources: &self.resources,
                    layout: self.desktop.layout(),
                    now,
                    game: &view,
                    pregame: cx.pregame(),
                    keyboard: &self.keyboard,
                    settings: &self.settings,
                    map_teleport_allowed: false,
                    classic: &self.classic,
                };
                self.desktop
                    .dispatch_panel("hud", ControlEvent::Action(action), &context);
                self.desktop.finish_chat_focus(&context);
                self.carry_out_chat_entries(cx, now);
            } else {
                retained.push(action);
            }
        }
        self.ui_actions = retained;
        let mut retained = Vec::new();
        for input in self.inputs.split_off(first_input) {
            if self.desktop.focused_control() == Some("chat:input")
                && matches!(input, Input::Key { .. } | Input::Text(_))
            {
                let view = cx.hud().view(cx.objects());
                let context = Context {
                    resources: &self.resources,
                    layout: self.desktop.layout(),
                    now,
                    game: &view,
                    pregame: cx.pregame(),
                    keyboard: &self.keyboard,
                    settings: &self.settings,
                    map_teleport_allowed: false,
                    classic: &self.classic,
                };
                self.desktop.input(input, &context);
                self.desktop.finish_chat_focus(&context);
                self.carry_out_chat_entries(cx, now);
            } else {
                retained.push(input);
            }
        }
        self.inputs.extend(retained);
    }
    /// One key transition: the fixed keys, the key map, then the text fields.
    fn key_input<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        vk: usize,
        pressed: bool,
        text: Option<&str>,
        clipboard: &mut dyn Clipboard,
    ) -> Option<Input> {
        use crate::widgets::Key;
        let Ok(vk) = u16::try_from(vk) else {
            return None;
        };
        match vk {
            0x10 | 0xA0 | 0xA1 => self.shift = pressed,
            0x11 | 0xA2 | 0xA3 => self.ctrl = pressed,
            0x12 | 0xA4 | 0xA5 => self.alt = pressed,
            _ => {}
        }
        // Alt+Enter goes neither to the bindings nor to the interface: the window switches
        // between a window and full screen.
        if self.alt && vk == 0x0D {
            return None;
        }
        let help = self
            .desktop
            .focused_panel()
            .is_some_and(|id| id.starts_with("help-"));
        // The modifiers held: a key bound with them takes their chord; a key bound only plainly
        // still works with them held.
        let modifiers = (u8::from(self.shift) * crate::keystore::SHIFT)
            | (u8::from(self.ctrl) * crate::keystore::CTRL)
            | (u8::from(self.alt) * crate::keystore::ALT);
        // The copy key copies selected text before the key map sees it, so a selection in the
        // chat log is copied rather than the character strafing.
        if !help && self.ctrl && pressed && vk == 0x43 {
            if let Some(text) = self.desktop.selected_text() {
                clipboard.set(&text);
                return None;
            }
        }
        let repeat = pressed && !self.held_keys.insert(vk);
        if !pressed {
            self.held_keys.remove(&vk);
        }
        if self.keyboard_event(cx, vk, pressed, repeat, modifiers) && !self.desktop.modal_open() {
            return None;
        }
        if !pressed {
            return None;
        }
        if cx.pregame().in_world && !self.desktop.editing() && !self.desktop.modal_open() && !help {
            return None;
        }
        if self.ctrl && !help {
            return match vk {
                0x41 => Some(Input::Key {
                    key: Key::SelectAll,
                    shift: false,
                }),
                0x56 => clipboard.get().map(Input::Text),
                0x43 | 0x58 => {
                    if let Some(text) = self.desktop.selected_text() {
                        clipboard.set(&text);
                    }
                    (vk == 0x58).then_some(Input::Key {
                        key: Key::Delete,
                        shift: false,
                    })
                }
                _ => None,
            };
        }
        let world_keys =
            cx.pregame().in_world && !self.desktop.editing() && !self.desktop.modal_open() && !help;
        let key = match vk {
            0x1B if world_keys => None,
            0x1B => Some(Key::Escape),
            0x25 => Some(if self.ctrl { Key::WordLeft } else { Key::Left }),
            0x27 => Some(if self.ctrl {
                Key::WordRight
            } else {
                Key::Right
            }),
            0x21 => Some(Key::PageUp),
            0x22 => Some(Key::PageDown),
            0x2E => Some(Key::Delete),
            0x09 => Some(Key::Tab),
            0x0D => Some(Key::Enter),
            0x08 => Some(Key::Backspace),
            0x26 => Some(Key::Up),
            0x28 => Some(Key::Down),
            0x24 => Some(Key::Home),
            0x23 => Some(Key::End),
            _ => None,
        };
        if let Some(key) = key {
            return Some(Input::Key {
                key,
                shift: self.shift,
            });
        }
        match text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
            Some(text) => Some(Input::Text(text.to_owned())),
            None if help && !matches!(vk, 0x10 | 0x11 | 0xA0..=0xA3) => Some(Input::Key {
                key: Key::Other,
                shift: self.shift,
            }),
            None => None,
        }
    }
    pub fn keyboard_event<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        vk: u16,
        pressed: bool,
        repeat: bool,
        modifiers: u8,
    ) -> bool {
        if pressed
            && self
                .desktop
                .focused_control()
                .is_some_and(|id| id == "chat:input" || id == "input")
        {
            // Escape leaves the chat entry, and so does the key that enters and leaves it.
            if vk == 0x1B {
                self.desktop.focus_control("");
                return true;
            }
            let name = match vk {
                0x26 => Some("PreviousMessage"),
                0x28 => Some("NextMessage"),
                _ => None,
            };
            if let Some(name) = name {
                self.ui_actions.push(name.into());
                return true;
            }
        }
        let Some(bindings) = &mut self.bindings else {
            return false;
        };
        match bindings.key(vk, pressed, repeat, modifiers) {
            Ok(outcome) => {
                let consumed = outcome.consumed || !outcome.actions.is_empty();
                self.key_outcome(cx, outcome);
                consumed
            }
            Err(error) => {
                self.desktop
                    .show_dialog("key-error".into(), error, vec![], vec![]);
                true
            }
        }
    }
    /// Focus and capture are projected into the shared input stack before each device message.
    pub fn input_scope(&self, key: Option<u16>) -> (bool, bool, bool) {
        let capture = self
            .bindings
            .as_ref()
            .is_some_and(|b| key.map_or_else(|| b.is_capturing(), |key| b.captures_key(key)));
        (self.desktop.editing(), self.desktop.modal_open(), capture)
    }

    /// A widget owns this keyboard event before gameplay sees it; releases still reach input.
    pub fn keyboard_barrier(&self, key: Option<u16>) -> bool {
        self.desktop
            .focused_panel()
            .is_some_and(|id| id.starts_with("help-"))
            || (self.ctrl && key == Some(0x43) && self.desktop.selected_text().is_some())
    }
    pub fn chat_focused(&self) -> bool {
        self.desktop.focused_control() == Some("chat:input")
    }

    /// A mapped action from the shared input manager, delivered before the next host message.
    pub fn mapped_action<S: Host>(&mut self, cx: &mut Cx<'_, S>, event: dereth_input::InputEvent) {
        // Text editing is a widget operation; the shared maps supply its typing barrier.
        if matches!(event.input_map.0, 1 | 7 | 8 | 9 | 10) {
            return;
        }
        if event.action == dereth_client_contract::actions::chat_entry::TOGGLE_CHAT_ENTRY
            && event.start
            && self.desktop.focused_control() == Some("chat:input")
        {
            self.desktop.focus_control("");
            return;
        }
        if event.action == dereth_client_contract::actions::dereth::REPEAT_LAST_MESSAGE
            && event.start
            && self.chat_recall()
        {
            return;
        }
        if dereth_input::presentation::find(event.input_map, event.action).is_some_and(|row| {
            row.not_used(dereth_input::presentation::Interface::Classic)
                .is_some()
        }) {
            return;
        }
        let first = self.inputs.len();
        self.action_from_key(cx, event.to_action());
        self.finish_chat_keyboard(cx, first);
    }

    /// Characters already accepted by the shared text-mode and ignore-next-character gates.
    pub fn mapped_characters<S: Host>(&mut self, cx: &mut Cx<'_, S>, chars: Vec<char>) {
        for ch in chars.into_iter().filter(|ch| !ch.is_control()) {
            let first = self.inputs.len();
            if ch == ' ' && self.desktop.focused_control() == Some("chat:input") {
                self.inputs.push(Input::Key {
                    key: crate::widgets::Key::Space,
                    shift: self.shift,
                });
            }
            self.inputs.push(Input::Text(ch.to_string()));
            self.finish_chat_keyboard(cx, first);
        }
    }

    /// The right mouse button pressed or released at (`x`, `y`); returns what the interface sees.
    ///
    /// With right-click mouse look on, holding the button over the world looks around as the
    /// mouse-look key does: the camera's own mouse look starts with the press and ends with the
    /// release. The release also reaches the world's click handler, which examines on a click and
    /// not after a look. The Help book takes the release instead of the press.
    fn right_button<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        down: bool,
        x: i32,
        y: i32,
    ) -> Option<Input> {
        use dereth_client_contract::actions::{camera, Action};
        let help = self
            .desktop
            .panel_at(x, y)
            .is_some_and(|id| id.starts_with("help-"));
        let over = self.desktop.pointer_over_panel(x, y);
        let in_world = cx.pregame().in_world;
        if !down || !over {
            let look = down
                && in_world
                && crate::keyboard_runtime::classic_bits()
                    & crate::keyboard_runtime::RIGHT_CLICK_LOOK
                    != 0;
            if look != cx.mouse_look() {
                cx.inject_action(if look {
                    Action::begin(camera::TOGGLE_MOUSELOOK)
                } else {
                    Action::end(camera::TOGGLE_MOUSELOOK)
                });
            }
            cx.mouse_look_button(look);
        }
        // With right-click mouse look off, holding the button in the 3D view steers, and a press
        // that steers examines nothing, wherever it lands.
        let steered = self.steering.active();
        let steer = if !down {
            self.steering.release()
        } else if !over
            && in_world
            && crate::keyboard_runtime::classic_bits() & crate::keyboard_runtime::RIGHT_CLICK_LOOK
                == 0
        {
            let run = cx.model().player_system.options.toggle_run();
            self.steering.press(self.desktop.game_rect(), x, y, run)
        } else {
            vec![]
        };
        self.actions.extend(steer);
        if !down && in_world && !help {
            cx.pointer(right_release(x, y, over || steered));
        }
        (if help { !down } else { down }).then_some(Input::RightClick { x, y })
    }
    fn keyboard_focus_lost<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        self.preview_held = None;
        let steer = self.steering.release();
        self.actions.extend(steer);
        self.shift = false;
        self.ctrl = false;
        self.alt = false;
        if let Some(bindings) = &mut self.bindings {
            let result = bindings.focus_lost();
            self.key_outcome(cx, result);
        }
    }
    /// Release transient device state before this front end is suspended.
    pub fn suspend<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        self.keyboard_focus_lost(cx);
        cx.mouse_look_button(false);
        cx.accept_actions(std::mem::take(&mut self.actions));
        // A press still held ends here: its release reaches the other interface, and the
        // window holding it would otherwise take this interface's next press for its own.
        {
            let view = cx.hud().view(cx.objects());
            let context = Context {
                resources: &self.resources,
                layout: self.desktop.layout(),
                now: dereth_primitives::LocalTime(cx.now()),
                game: &view,
                pregame: cx.pregame(),
                keyboard: &self.keyboard,
                settings: &self.settings,
                map_teleport_allowed: false,
                classic: &self.classic,
            };
            self.desktop.release_pointer(&context);
        }
        self.desktop.drag_payload = None;
        self.inputs.clear();
        self.ui_actions.clear();
        self.desktop.dismiss_dialog("resolution");
        self.resolution_prompt = None;
    }

    /// The classic key map as it now is.
    pub fn set_classic_keys(&mut self, keys: crate::keystore::ClassicKeys) {
        if let Some(bindings) = &mut self.bindings {
            bindings.set_keys(&keys);
            self.keyboard = bindings.snapshot();
        }
        self.classic_keys = keys;
    }

    /// What the key page asked of the classic key map since the last call, oldest first.
    pub fn take_key_store_requests(&mut self) -> Vec<crate::keystore::KeyStoreRequest> {
        self.bindings
            .as_mut()
            .map(|b| std::mem::take(&mut b.requests))
            .unwrap_or_default()
    }

    /// An action as if its key had been pressed and let go: a window toggle or a chat command to
    /// the interface's own windows, everything else to the game.
    pub fn press_action(&mut self, id: dereth_client_contract::actions::ActionId) {
        use dereth_client_contract::actions::{names, Action};
        let name = names::enum_name_for_action(id);
        if is_ui_action(&name) {
            self.ui_actions.push(name);
        } else {
            self.actions.push(Action::begin(id));
            self.actions.push(Action::end(id));
        }
    }

    /// One action a key fired, to whatever answers it in this interface: the shortcut bar, the
    /// chat entry, the help book and the cancel key here; a window's toggle to the windows; the
    /// mouse look and this interface's own settings to the host; everything else, hold sidestep
    /// and the run key among them, to the game.
    fn action_from_key<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        action: dereth_client_contract::actions::Action,
    ) {
        use dereth_client_contract::actions::{
            camera, chat_entry, dereth as own, names, quickslot,
        };
        let id = action.id;
        let start = action.is_start();
        let quiet = self.desktop.modal_open();
        // The mouse look key and the keys that flip one of this interface's settings.
        let host_command = match id {
            camera::TOGGLE_MOUSELOOK => Some("ShiftView"),
            own::PLAYER_OPTION_AUTO_CREATE_SHORTCUTS => Some("AutoCreateShortcuts"),
            own::TOGGLE_INVERT_MOUSE_LOOK => Some("InvertMouseLook"),
            own::TOGGLE_RIGHT_CLICK_MOUSE_LOOK => Some("RightClickToMouseLook"),
            own::TOGGLE_STRETCH_UI => Some("StretchUI"),
            own::TOGGLE_MUTE_ON_LOSING_FOCUS => Some("MuteOnLosingFocus"),
            _ => None,
        };
        if let Some(command) = host_command {
            if action.phase == dereth_client_contract::actions::ActionPhase::Repeat {
                return;
            }
            if let Err(error) = crate::keyboard_runtime::handle(cx, command, start) {
                self.desktop
                    .show_dialog("key-error".into(), error, vec![], vec![]);
            }
            return;
        }
        let name = names::enum_name_for_action(action.id);
        let shortcut = quickslot::classic_number(id);
        match id {
            _ if !start => {}
            _ if shortcut.is_some() => {
                if !quiet && action.phase != dereth_client_contract::actions::ActionPhase::Repeat {
                    self.use_shortcut(cx, shortcut.unwrap_or(1) - 1);
                }
            }
            quickslot::CREATE if !quiet => self.create_shortcut(cx),
            own::CANCEL => self.inputs.push(Input::Key {
                key: crate::widgets::Key::Escape,
                shift: false,
            }),
            own::REPEAT_LAST_MESSAGE => {}
            own::TOGGLE_TRADE_PANEL => self.ui_actions.push("TradePanel".into()),
            own::TOGGLE_SPELL_RESEARCH_PANEL => self.ui_actions.push("SpellResearchPanel".into()),
            _ if (id == chat_entry::BEGIN_CHAT_MODE || id == chat_entry::TOGGLE_CHAT_ENTRY)
                && quiet => {}
            _ if is_ui_action(&name) => self.ui_actions.push(name.clone()),
            _ => {}
        }
        if !is_ui_action(&name) && !is_interface_action(id) {
            self.actions.push(action);
        }
    }

    /// A shortcut's key: in magic combat, cast that spell of the spell bar's tab; with a targeted
    /// use armed, make that shortcut the target; with the examine cursor, examine it; otherwise
    /// use it.
    fn use_shortcut<S: Host>(&mut self, cx: &mut Cx<'_, S>, slot: u32) {
        use dereth_client_runtime::interaction::TargetMode;
        let target_mode = cx.target_mode();
        let view = cx.hud().view(cx.objects());
        if view.combat_mode() == 8 {
            self.panel_events.push((
                "spell-favorites".into(),
                ControlEvent::Magic(
                    dereth_client_contract::view::MagicNotice::CastQuickslotSpell {
                        slot: slot as usize,
                    },
                ),
            ));
            return;
        }
        if let Some(object) = view.shortcut(slot) {
            self.desktop.requests.push(match target_mode {
                TargetMode::UseTarget => UiRequest::ExecuteTargetItem(object),
                TargetMode::Examine => UiRequest::Examine(object),
                _ => UiRequest::Use(object),
            });
        }
    }

    /// The make-a-shortcut key: the selection goes on the first free shortcut.
    fn create_shortcut<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        let view = cx.hud().view(cx.objects());
        if let Some(object) = view.selected_object() {
            self.desktop
                .requests
                .push(UiRequest::CreateShortcut(object));
        }
    }

    fn key_outcome<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        outcome: crate::keybindings::KeyOutcome,
    ) {
        use crate::keybindings::CaptureResult;
        match outcome.capture {
            CaptureResult::Conflict(label) => self.desktop.show_dialog(
                "binding-conflict".into(),
                format!("This key is assigned to {label}. Reassign it?"),
                vec![PanelAction::Host(HostAction::ConfirmBinding(true))],
                vec![PanelAction::Host(HostAction::ConfirmBinding(false))],
            ),
            CaptureResult::Rejected(text) => {
                self.desktop
                    .show_dialog("binding-rejected".into(), text, vec![], vec![])
            }
            _ => {}
        }
        for action in outcome.actions {
            self.action_from_key(cx, action);
        }
        if let Some(bindings) = &self.bindings {
            self.keyboard = bindings.snapshot();
        }
    }
    fn host_action<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        origin: u64,
        action: HostAction,
    ) -> Result<(), String> {
        if let Some(bindings) = &mut self.bindings {
            if bindings.handle(&action)? {
                self.keyboard = bindings.snapshot();
                return Ok(());
            }
        }
        let ask = |cx: &mut Cx<'_, S>, request: UiRequest| cx.queue(Vec::new(), vec![request]);
        match action {
            HostAction::KeyboardOnLeaving => {
                self.keyboard_on_leaving = Some(cx.now());
            }
            HostAction::Quit => {
                self.quit_requested = true;
                cx.quit_game();
            }
            HostAction::VendorSellAll => ask(cx, UiRequest::VendorSellAll),
            HostAction::CloseGroundForced => {
                if let Some(ground) = cx.model().ground_object.filter(|g| g.0 != 0) {
                    ask(cx, UiRequest::CloseExternalContainer(ground));
                }
            }
            HostAction::CloseVendorForced => ask(cx, UiRequest::VendorClose),
            HostAction::ClassicHelp(context) => {
                if cx.config().display.full_screen {
                    let id = if context == 50 {
                        "help-chargen"
                    } else {
                        "help-game"
                    };
                    if crate::help::make(id, self.resources.help.as_ref()).is_some() {
                        self.keyboard_focus_lost(cx);
                        self.panel_actions.push(PanelAction::Open(id.into()));
                    } else {
                        self.desktop.show_dialog(
                            "help-unavailable".into(),
                            "The local Help book is not available.".into(),
                            vec![],
                            vec![],
                        );
                        self.desktop
                            .set_dialog_labels("help-unavailable", "OK".into(), None);
                    }
                } else {
                    ask(
                        cx,
                        UiRequest::DisplayChatText {
                            feedback: dereth_client_contract::feedback::Feedback::WARNING,
                            channel: 0x1a,
                            text: "Can not run help in windowed mode!".into(),
                        },
                    );
                }
            }
            HostAction::PrintClassicHelp { .. } => {
                self.desktop.show_dialog(
                    "help-print-error".into(),
                    "Printing is not available.".into(),
                    vec![],
                    vec![],
                );
                self.desktop
                    .set_dialog_labels("help-print-error", "OK".into(), None);
            }
            HostAction::ClassicShortcutDrop { object, slot, from } => {
                use dereth_client_contract::view::DropTarget;
                let target = match from {
                    Some(from) => DropTarget::ShortcutAlias {
                        slot,
                        from: i32::try_from(from).unwrap_or(-1),
                    },
                    None => DropTarget::ShortcutSlot(slot),
                };
                ask(
                    cx,
                    UiRequest::DragDrop {
                        item: object,
                        target,
                    },
                );
            }
            HostAction::DialogAnswer { id, accepted } => self.dialogs.answer(&id, accepted),
            HostAction::ApplyClassicSettings(s) => {
                self.field_of_view_preview = None;
                if let Some(mut host) = self.settings_host.take() {
                    let result = host.apply(cx, s, true);
                    self.settings = host.snapshot();
                    self.settings_host = Some(host);
                    cx.queue(Vec::new(), result?);
                }
            }
            HostAction::PreviewClassicSettings(s) => {
                if let Some(mut host) = self.settings_host.take() {
                    let result = host.preview(cx, &s);
                    self.settings = host.snapshot();
                    self.settings_host = Some(host);
                    result?;
                }
            }
            HostAction::DefaultClassicSettings(s) => {
                if let Some(mut host) = self.settings_host.take() {
                    let result = host.defaults(cx, s);
                    self.settings = host.snapshot();
                    self.settings_host = Some(host);
                    cx.queue(Vec::new(), result?);
                }
            }
            HostAction::PreviewFieldOfView(degrees) => {
                self.field_of_view_preview = Some((degrees, stored_field_of_view()));
            }
            HostAction::ResetClassicSettings => {
                self.field_of_view_preview = None;
                if let Some(mut host) = self.settings_host.take() {
                    let result = host.reset(cx);
                    self.settings = host.snapshot();
                    self.settings_host = Some(host);
                    cx.queue(Vec::new(), result?);
                }
            }
            HostAction::FocusControl(id) => {
                self.desktop.focus_control(&id);
            }
            HostAction::StartTell(name) => self.pending_tell = Some(name),
            HostAction::ConfirmBinding(accepted) => {
                if let Some(bindings) = &mut self.bindings {
                    bindings.confirm_capture(accepted)?;
                    self.keyboard = bindings.snapshot();
                }
            }
            HostAction::CombatMode(raw) => ask(cx, UiRequest::SetCombatMode(raw)),
            HostAction::SocialTarget(mode) => {
                self.pending_social = if mode == 0 {
                    None
                } else {
                    Some((origin, mode))
                };
                self.social_pick = false;
            }
            HostAction::LocalFeedback { text, severity } => {
                self.local_feedback(cx, text, severity);
            }
            HostAction::SplitForPanel { object, amount } => {
                let world = cx.model();
                match world.weenie(object) {
                    Some(item) => {
                        let wcid = item.pwd.wcid;
                        let max = u32::from(item.pwd.stack_size.unwrap_or(1));
                        let name = item.display_name(
                            dereth_client_model::weenie::NameType::Appropriate,
                            world.material_name(item.pwd.material_type.unwrap_or(0)),
                        );
                        self.pending_split = Some((origin, wcid, amount.max(1)));
                        ask(
                            cx,
                            UiRequest::HouseSplitItem {
                                item: object,
                                split: amount,
                                max,
                            },
                        );
                        self.local_feedback(
                            cx,
                            format!("Splitting the {name} before adding to housing panel"),
                            crate::panels::FeedbackSeverity::Information,
                        );
                    }
                    None => self.callbacks.push((origin, ControlEvent::SplitFailed)),
                }
            }

            HostAction::CharacterOptions {
                words,
                timestamp_format,
                save,
            } => {
                // The page sets only the bits it shows; every other bit of the two words (this
                // interface's own settings, which live in the profile, and the options set from
                // elsewhere, such as appearing offline) keeps what the character holds now.
                let shown = crate::character_options_model::shown_bits();
                let options = &cx.model().player_system.options;
                let old = [options.options, options.options2];
                let word = (words[0] & shown[0]) | (options.options & !shown[0]);
                let word2 = (words[1] & shown[1]) | (options.options2 & !shown[1]);
                // Each named option the page changed goes through the game's own option change,
                // as the other interface's page sends it: an option the server acts on at once
                // (the chat channels, the fellowship and allegiance options) is told to it at
                // once, and the rest wait for the save below.
                for (option, on) in changed_options(old, [word, word2]) {
                    ask(cx, UiRequest::SetPlayerOption(option, on));
                }
                self.classic.option_words = words;
                self.classic.timestamp_format.clone_from(&timestamp_format);
                ask(
                    cx,
                    UiRequest::SetOptionWords {
                        options: word,
                        options2: word2,
                        timestamp_format: Some(timestamp_format),
                        save,
                    },
                );
                crate::keyboard_runtime::sync_options(cx);
            }
            HostAction::AllegianceSend { action, target } => {
                use dereth_client_contract::view::AllegianceAction;
                let name = cx
                    .hud()
                    .view(cx.objects())
                    .name(target)
                    .map(str::to_owned)
                    .unwrap_or_default();
                let prompt = match action {
                    AllegianceAction::Swear => {
                        format!("\nAre you sure you want to swear allegiance to {name}?\n\n(Default is No)")
                    }
                    AllegianceAction::Break => {
                        format!("\nAre you sure you want to break allegiance with {name}?\n\n(Default is No)")
                    }
                    AllegianceAction::Kick => {
                        format!("\nAre you sure you want to remove {name} from your allegiance?\n\n(Default is No)")
                    }
                };
                ask(
                    cx,
                    UiRequest::AllegianceConfirmation {
                        action,
                        target,
                        prompt,
                    },
                );
            }
            HostAction::MapTeleport { lx, ly } => {
                if self.map_allowed(cx) {
                    ask(cx, UiRequest::MapTeleport { x: lx, y: ly });
                }
            }
            HostAction::MapClick { ns, ew, button } => {
                self.map_clicks
                    .push(dereth_client_contract::panels::map::MapClick {
                        ns,
                        ew,
                        button,
                        ctrl: self.ctrl,
                        shift: self.shift,
                        alt: self.alt,
                    });
            }
            HostAction::TestSpellFormula { components } => {
                ask(cx, UiRequest::TestSpellFormula { components });
            }
            HostAction::QueryHouse => ask(cx, UiRequest::QueryHouse),
            HostAction::OpenTrade(partner) => ask(cx, UiRequest::OpenTrade(partner)),
            HostAction::AbuseLog {
                target,
                enabled,
                complaint,
            } => ask(
                cx,
                UiRequest::AbuseLogStatus {
                    target,
                    enabled,
                    complaint,
                },
            ),
            other => {
                return Err(format!(
                    "Classic host action awaiting integration: {other:?}"
                ))
            }
        }
        Ok(())
    }
    fn cancel_pending_split(&mut self) {
        if let Some((origin, _, _)) = self.pending_split.take() {
            self.callbacks.push((origin, ControlEvent::SplitFailed));
        }
    }
    fn map_allowed<S: Host>(&self, cx: &Cx<'_, S>) -> bool {
        cx.model()
            .player_qualities()
            .and_then(|q| q.bools.as_ref())
            .is_some_and(|b| {
                [0x2c, 0x2d, 0x61]
                    .iter()
                    .any(|k| b.get(k).copied().unwrap_or(false))
            })
    }
    fn refresh_classic<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        (self.classic.active_right, self.classic.active_bottom) = self.desktop.active_regions();
        // A spell learned (from a scroll or a spell research test alike) is made the spellbook's
        // current spell, and the spellbook page shows it.
        let world = cx.model();
        let book: std::collections::BTreeSet<u32> = world
            .player_qualities()
            .and_then(|q| q.spell_book.as_ref())
            .map(|b| b.keys().copied().collect())
            .unwrap_or_default();
        let added = cx.hud().stats.spells_added;
        if let Some(spell) = learned_spell(
            self.known_spells.as_ref(),
            &book,
            added != self.spells_added_seen,
        ) {
            self.panel_actions.push(PanelAction::OpenSpell {
                id: "spellbook".into(),
                spell,
            });
        }
        self.spells_added_seen = added;
        self.known_spells = Some(book);
        self.classic.equipment_priority = world
            .player
            .and_then(|id| world.inventory(id))
            .map(|inv| inv.placements.iter().map(|p| (p.iid, p.priority)).collect())
            .unwrap_or_default();
        self.classic.book_edit_privileged = world
            .player_qualities()
            .and_then(|q| q.bools.as_ref())
            .is_some_and(|b| {
                [0x2c, 0x2d]
                    .iter()
                    .any(|k| b.get(k).copied().unwrap_or(false))
            });
        self.classic.portraits.clear();
        for (id, object) in world.tables.weenies.iter() {
            let own = object.qualities.as_ref().and_then(|q| q.dids.as_ref());
            if let Some(portrait) = portrait_of(own, world.appraisal.get(id)) {
                self.classic.portraits.insert(id, portrait);
            }
        }
        // The Character page shows this interface's own settings as their classic checkboxes.
        let own = crate::keyboard_runtime::CLASSIC_ONLY;
        let bits = crate::keyboard_runtime::classic_bits();
        self.classic.option_words = [
            (world.player_system.options.options & !own) | bits,
            world.player_system.options.options2,
        ];
        if let Some(module) = &world.player_system.module {
            self.classic.timestamp_format = module.timestamp_format.clone().unwrap_or_default();
        }
        {
            let view = cx.hud().view(cx.objects());
            let text = self.augmentation_sheet.text(&view, cx.store());
            self.classic.augmentations.clear();
            self.classic.augmentations.push_str(text);
        }
        if self.stretch_saved != Some(bits) {
            // Stretching or unstretching lays the open windows out again at once.
            if self
                .stretch_saved
                .is_some_and(|old| (old ^ bits) & crate::keyboard_runtime::STRETCH_UI != 0)
            {
                self.pending_size = Some(cx.present().size());
            }
            self.stretch_saved = Some(bits);
        }
        if let Some(code) = cx.hud_mut().classic_panels().abuse.take() {
            self.classic.abuse_response=match code {
                0x4b8=>Some("No character by that name exists. Please check your spelling and try again.".into()),
                0x4b9=>Some("You may not complain about yourself. You have only yourself to blame.".into()),
                0x4ba if cx.hud().view(cx.objects()).era_ui().launch_wording =>Some("Your complaint has been registered.\nThanks for bringing it to our attention.".into()),
                0x4ba=>Some("Your complaint has been received.\nCommunication from the implicated party is being logged for later review by admins.\n\nThank you.".into()),
                _=>None,
            };
        }
        self.chat_filter = cx
            .hud()
            .view(cx.objects())
            .chat_window_filter(dereth_client_contract::options::sheet::window::MAIN)
            .unwrap_or(dereth_client_contract::options::sheet::MAIN_WINDOW_DEFAULT_FILTER);
        for line in cx.hud_mut().take_chat_lines(0) {
            self.chat_line(
                u32::from(line.ty),
                line.prefix.unwrap_or_default(),
                &line.body,
                line.window,
            );
        }
        if self.classic.chat.len() > 2000 {
            self.classic.chat.drain(..self.classic.chat.len() - 2000);
        }
    }
    /// One line for the classic chat, from the game's chat feed or the history a switch hands
    /// over.
    pub fn chat_line(&mut self, ty: u32, prefix: String, body: &str, window: u32) {
        use dereth_client_contract::chat::interface::{route, window::MAIN, Routed};
        if route(MAIN, self.chat_filter, ty, window) != Routed::Accepted {
            return;
        }
        let body = dereth_client_contract::chat::interface::add_text_to_scroll_trim(body);
        let text = format!("{prefix}{body}");
        self.classic.chat.push((ty, chat_text(&text)));
    }
    /// The classic interface comes up: its help book, its own settings and key map, its settings
    /// page's capabilities and its first screen.
    ///
    /// # Errors
    /// The key map cannot be read or the settings file is damaged.
    /// Read the data files again after a data patch: the art reads the portal as the patch left
    /// it, and every picture and preview made from the files before is let go, to be made again
    /// from the new records when it is next drawn.
    pub fn reread_files<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        if let Some(art) = &self.resources.art {
            match dereth_classic_dat::ClassicPortal::of_store(cx.store()) {
                Some(portal) => art.reread(portal),
                None => tracing::warn!(
                    "the reopened data files hold no portal for the classic interface; it keeps                      the one it had"
                ),
            }
        }
        if let Some(canvas) = &mut self.canvas {
            canvas.forget_pictures(cx.present_mut());
        }
        self.previews.forget_built();
    }
    /// The presentation is another one: everything drawn is uploaded to it again.
    pub fn forget_uploads(&mut self) {
        if let Some(canvas) = &mut self.canvas {
            canvas.forget_uploads();
        }
        self.previews.forget_built();
    }
    /// Take `land` as what the map page draws for the drawn map, where the canvas doesn't hold it
    /// already. Whether the canvas holds it now.
    pub fn take_drawn_land<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        land: &std::sync::Arc<dereth_scene::world_map::Pixels>,
    ) -> bool {
        let Some(canvas) = &mut self.canvas else {
            return false;
        };
        let held = |had: &std::sync::Arc<_>| std::sync::Arc::ptr_eq(had, land);
        if canvas.has_drawn_land() && self.drawn_land.as_ref().is_some_and(held) {
            return true;
        }
        let rgba = land
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|[b, g, r, a]| [*r, *g, *b, *a])
            .collect();
        canvas.set_drawn_land(cx.present_mut(), (land.width, land.height), rgba);
        self.drawn_land = Some(std::sync::Arc::clone(land));
        true
    }
    /// What the next new character is made from.
    ///
    /// # Errors
    /// The world's creation tables could not be loaded.
    pub fn creation_data(
        &self,
    ) -> Result<std::rc::Rc<crate::panels::pregame::data::CreationData>, String> {
        self.resources.creation.clone()
    }
    /// The world's creation data as its files now are, which the next new character is made from.
    pub fn set_creation_data(
        &mut self,
        creation: Result<std::rc::Rc<crate::panels::pregame::data::CreationData>, String>,
    ) {
        self.resources.creation = creation;
        self.resources.read_creation_chrome();
    }
    pub fn start<S: Host>(&mut self, cx: &mut Cx<'_, S>) -> Result<(), String> {
        let migration = crate::settings_host::Migration::new(&self.paths.state);
        migration.before_defaults();
        let bindings = crate::keybindings::KeyBindings::new(&self.classic_keys);
        self.keyboard = bindings.snapshot();
        self.bindings = Some(bindings);
        let size = cx.present().size();
        self.canvas = Some(
            Canvas::new(
                std::sync::Arc::clone(
                    self.resources
                        .art
                        .as_ref()
                        .ok_or("Classic art unavailable")?,
                ),
                size,
            )
            .map_err(|e| e.to_string())?,
        );
        self.resources.fonts = self.canvas.as_ref().expect("canvas created").font_metrics();
        self.desktop.set_fonts(self.resources.fonts.clone());
        self.resources.read_creation_chrome();
        self.settings.hardware_acceleration = true;
        // The detail-texture boxes are live wherever the page can be opened: the scene draws
        // all three classes of detail texture.
        self.settings.detail_available = true;
        self.settings.sound_available = cx.audio_mut().is_some();
        self.settings.resolutions = cx
            .display_modes()
            .into_iter()
            // The presentation refuses anything smaller than 800x600.
            .filter(|&(w, h)| w >= 800 && h >= 600)
            .collect();
        self.settings.resolutions.sort_unstable();
        self.settings.resolutions.dedup();
        self.settings.effects = true;
        self.settings.ambient = true;
        self.settings.interface = true;
        self.settings.stereo = true;
        self.settings.effects_volume = 0.66;
        self.settings.ambient_volume = 0.66;
        // With nothing saved, the slider starts where the world's brightness already is.
        self.settings.brightness =
            crate::settings_host::slider_of_brightness(cx.config().render.screen_brightness);
        self.settings.performance = 0.5;
        self.settings.camera_stiffness = 0.23;
        self.settings.auto_degrade = true;
        self.settings.resolution = self
            .settings
            .resolutions
            .iter()
            .position(|s| *s == size)
            .unwrap_or(0);
        migration.after_defaults(&self.settings);
        let host = crate::settings_host::SettingsHost::load(self.settings.clone())?;
        self.settings = host.snapshot();
        self.settings_host = Some(host);
        let in_world = cx.pregame().in_world;
        let initial = if in_world {
            "hud".to_owned()
        } else if self.initial_panel == "login"
            && !cx.pregame().received_set
            && (cx.pregame().has_packet_controller || cx.config().connect)
        {
            "startup".to_owned()
        } else {
            self.initial_panel.clone()
        };
        {
            let view = cx.hud().view(cx.objects());
            let context = Context {
                resources: &self.resources,
                layout: self.desktop.layout(),
                now: dereth_primitives::LocalTime(cx.now()),
                game: &view,
                pregame: cx.pregame(),
                keyboard: &self.keyboard,
                settings: &self.settings,
                map_teleport_allowed: false,
                classic: &self.classic,
            };
            self.desktop.open(&initial, &context);
            if in_world {
                self.desktop.open("inventory", &context);
            }
        }
        self.last_in_world = in_world;
        self.initialize_settings(cx)
    }
    /// One pass of the shared dialog service, its questions in classic boxes.
    pub fn service_dialogs<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        now: dereth_primitives::LocalTime,
    ) {
        let mut presenter = Presenter {
            dialogs: &mut self.dialogs,
            desktop: &mut self.desktop,
            accepting: self.last_in_world,
        };
        cx.service_dialogs(Some(&mut presenter), now);
    }
    /// One talk-focus notice: true when the talk focus falls back to All.
    pub fn talk_focus_notice(
        &mut self,
        focus: dereth_client_model::chat::TalkFocus,
        notice: dereth_client_model::chat::TalkFocusNotice,
    ) -> bool {
        let _ = (focus, notice);
        false
    }
    pub fn open_vendor_buying(&mut self) {
        self.panel_events
            .push(("vendor".into(), ControlEvent::Activate("tab1".into())));
    }
    pub fn deliver_power_bar_notices(
        &mut self,
        notices: Vec<dereth_client_model::combat::PowerBarNotice>,
    ) {
        for notice in notices {
            self.overlay.power_bar_notice(notice);
        }
        self.classic.classic_power_level = Some(self.overlay.classic_power_level());
    }
    pub fn emit_magic_notices(&mut self, notices: Vec<dereth_client_contract::view::MagicNotice>) {
        self.panel_events.extend(
            notices
                .into_iter()
                .map(|notice| ("spell-favorites".into(), ControlEvent::Magic(notice))),
        );
    }
    pub fn close_examine_panel(&mut self) {
        self.close_panels.push("examine".into());
    }
    pub fn dispatch_input_action(&mut self, action: u32) -> Option<bool> {
        let name = dereth_client_contract::actions::names::enum_name_for_action(
            dereth_client_contract::actions::ActionId(action),
        );
        if is_ui_action(&name) {
            self.ui_actions.push(name);
            Some(true)
        } else {
            None
        }
    }
    /// A notice the game raised for the object panels: the windows it opens and closes.
    pub fn object_panel_notice(
        &mut self,
        world: &dereth_client_model::World,
        notice: &dereth_client_model::Notice,
    ) -> Vec<UiRequest> {
        use dereth_client_model::Notice;
        if let Notice::SelectionChanged { current, .. } = notice {
            self.flash_notices.push(*current);
        }
        let open = match notice {
            Notice::OpenBook(id) => Some(("book", *id)),
            Notice::OpenVendor { vendor, .. } => Some(("vendor", *vendor)),
            Notice::OpenSalvagePanel(id) => Some(("salvage", *id)),
            Notice::OpenContainedContainer(id) => Some(("inventory", *id)),
            Notice::SetGroundObject(id) if id.0 != 0 => Some(("external-container", *id)),
            Notice::OpenSecureTrade { source } => Some(("trade", *source)),
            Notice::TradeRegistered { partner, .. } => Some(("trade", *partner)),
            Notice::BeginGame(id) => Some(("game-center", *id)),
            _ => None,
        };
        if let Some((id, object)) = open {
            self.panel_actions.push(PanelAction::OpenObject {
                id: id.into(),
                object,
            });
        }
        let close = match notice {
            Notice::CloseBook(_) => Some("book"),
            Notice::CloseVendor => Some("vendor"),
            Notice::CloseSecureTrade { .. } => Some("trade"),
            Notice::CloseSlumlord(_) => Some("maintenance"),
            Notice::SetGroundObject(id) if id.0 == 0 => Some("external-container"),
            _ => None,
        };
        if let Some(id) = close {
            self.close_panels.push(id.into());
        }
        // A failed attempt is broadcast to every panel; a pending split, like the housing
        // panel's pending request, is cleared without comparing the failed object ID.
        if matches!(notice, Notice::AttemptFailed { .. }) {
            self.cancel_pending_split();
        }
        if let Some((origin, wcid, count)) = self.pending_split {
            let id = match notice {
                Notice::ObjectCreated(id) => Some(*id),
                Notice::ItemAttributesChanged { object, kind } if kind & 1 != 0 => Some(*object),
                _ => None,
            };
            if let Some(id) = id.filter(|id| {
                world.weenie(*id).is_some_and(|w| {
                    w.pwd.wcid == wcid && u32::from(w.pwd.stack_size.unwrap_or(1)).max(1) == count
                })
            }) {
                self.callbacks.push((origin, ControlEvent::SplitReady(id)));
                self.pending_split = None;
            }
        }
        match notice {
            Notice::OpenContainedContainer(id) => vec![UiRequest::NewParentContainer(*id)],
            _ => Vec::new(),
        }
    }
    #[must_use]
    pub fn hides_world(&self) -> bool {
        !self.last_in_world
    }
    /// Whether one of the interface's own boxes, panels or controls is under `(x, y)` (a screen
    /// that fills the window only where one of its controls is).
    #[must_use]
    pub fn game_control_at(&self, x: i32, y: i32) -> bool {
        self.desktop.game_control_at(x, y)
    }
    #[must_use]
    pub fn pointer_over_game_view(&self, cursor: (i32, i32)) -> bool {
        self.desktop.game_rect().contains(cursor.0, cursor.1)
            && !self.desktop.pointer_over_panel(cursor.0, cursor.1)
    }
    #[must_use]
    pub fn game_viewport(&self) -> Option<dereth_primitives::Viewport> {
        if !self.last_in_world {
            return None;
        }
        let r = self.desktop.game_rect();
        Some(dereth_primitives::Viewport {
            x: r.x.max(0).unsigned_abs(),
            y: r.y.max(0).unsigned_abs(),
            width: r.w.max(0).unsigned_abs(),
            height: r.h.max(0).unsigned_abs(),
        })
    }
    #[must_use]
    pub fn examine_panel_open(&self) -> bool {
        self.desktop.is_visible("examine")
    }
    /// Where the portal-space swirl draws this frame: the 3D view in the world, the window before.
    pub fn place_portal_space(&mut self, size: (u32, u32)) {
        self.portal_rect = Some(if self.last_in_world {
            self.desktop.game_rect()
        } else {
            crate::panels::rect(0, 0, size.0 as i32, size.1 as i32)
        });
    }
    pub fn hand_on_actions(&mut self, actions: &mut dereth_client_runtime::actions::ActionQueue) {
        actions.submit(self.take_runtime_actions());
    }

    /// Actions declined by this interface, in dispatch order.
    pub fn take_runtime_actions(&mut self) -> Vec<dereth_client_contract::actions::Action> {
        std::mem::take(&mut self.actions)
    }
    /// The interface is shown again: its settings page reads the shared store again, which the
    /// other interface may have changed meanwhile.
    pub fn shown_again(&mut self) {
        self.field_of_view_preview = None;
        if let Some(host) = &mut self.settings_host {
            host.reload();
            self.settings = host.snapshot();
        }
    }
    pub fn set_display(&mut self, size: (i32, i32)) {
        self.pending_size = Some((size.0.max(1).unsigned_abs(), size.1.max(1).unsigned_abs()));
        self.screen.width = size.0.max(1).unsigned_abs();
        self.screen.height = size.1.max(1).unsigned_abs();
        if let Some(host) = &mut self.settings_host {
            host.resolution_readback((self.screen.width, self.screen.height), false);
            self.settings.resolution = host.snapshot().resolution;
        }
    }
    /// The classic interface's step of the frame: the game's notices to its windows, its windows'
    /// input, and what they ask for, carried out through the context.
    /// The message box's text for why the session ended, made again only when the reason changes:
    /// a network refusal's sentence is read out of the later files.
    fn refresh_disconnect_message<S: Host>(&mut self, cx: &Cx<'_, S>) {
        let pregame = cx.pregame();
        let seen = pregame
            .error
            .clone()
            .map(|e| (e, pregame.disconnect.clone()));
        if seen == self.disconnect_seen {
            return;
        }
        self.classic.disconnect_message = seen.as_ref().map(|(error, notice)| {
            let later = cx.store().interface_files();
            crate::disconnect::message(error, notice.as_ref(), Some(&*later))
        });
        self.disconnect_seen = seen;
    }

    pub fn ui_frame<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        now: dereth_primitives::LocalTime,
        notices: dereth_client_runtime::shell::UiNotices,
    ) {
        if let Err(error) = self.sync_settings(cx) {
            self.errors.push(error);
        }
        self.refresh_disconnect_message(cx);
        let version = cx.client_version();
        if self.classic.client_version != version {
            version.clone_into(&mut self.classic.client_version);
        }
        let in_world = cx.pregame().in_world;
        if in_world != self.last_in_world {
            self.cancel_pending_split();
            self.overlay.reset();
            self.flash_notices.clear();
        }
        // The contents of an opened chest or corpse arrive as the ground object's notice: it opens
        // the container window (and a cleared ground object closes it).
        for notice in notices.external_container {
            use dereth_client_contract::panels::external_container::ExternalContainerNotice;
            match notice {
                ExternalContainerNotice::SetGroundObject(object) if object.0 != 0 => {
                    self.panel_actions.push(PanelAction::OpenObject {
                        id: "external-container".into(),
                        object,
                    });
                }
                ExternalContainerNotice::SetGroundObject(_) => {
                    self.close_panels.push("external-container".into());
                }
                ExternalContainerNotice::ItemMoved { .. } => {}
            }
        }
        let game_visible = cx.model().minigame.visible;
        if self.game_visible && !game_visible {
            self.close_panels.push("game-center".into());
        }
        self.game_visible = game_visible;
        let word = cx.model().player_system.options.options;
        if self.options_seen != Some(word) {
            crate::keyboard_runtime::sync_options(cx);
            self.pending_size = Some(cx.present().size());
            self.options_seen = Some(word);
        }
        self.classic.cursor_mode = match cx.target_mode() {
            dereth_client_runtime::interaction::TargetMode::None => 0,
            dereth_client_runtime::interaction::TargetMode::Use => 1,
            dereth_client_runtime::interaction::TargetMode::Examine => 2,
            dereth_client_runtime::interaction::TargetMode::UseTarget => 4,
        };
        if let Some((x, y)) = self
            .inputs
            .iter()
            .rev()
            .find_map(|i| {
                if let Input::PointerMove { x, y } = i {
                    Some((*x, *y))
                } else {
                    None
                }
            })
            .or_else(|| {
                cx.last_cursor()
                    .map(|(x, y)| (to_i32_f64(x), to_i32_f64(y)))
            })
        {
            let over_view =
                self.desktop.game_rect().contains(x, y) && !self.desktop.pointer_over_panel(x, y);
            cx.hover((x, y), self.desktop.item_at(x, y), over_view, now);
        }
        // The panels read the HUD model during this step, so it is brought up to date first.
        cx.sync_hud();
        {
            let (hud, objects) = cx.hud_and_objects();
            hud.refresh_display_names(&objects.world);
            // The link lamp reads the time since the server was last heard from; the HUD's own
            // clock advances every frame, not only when a message arrives.
            hud.now = now;
            hud.link_status =
                dereth_client_runtime::net::link_status_holder::connection_status(now.0);
        }
        let examine = {
            use dereth_client_contract::view::GameView;
            cx.hud().view(cx.objects()).examine_request()
        };
        // Every examination the shared runtime starts (the identify key, the examine cursor, a
        // click in the world) opens the classic examination panel on its object.
        if examine != self.examine_seen {
            self.examine_seen = examine;
            if let Some((object, _)) = examine {
                self.examine_open = Some(object);
            }
        }
        self.classic.reply_targets = cx.hud().reply_targets(cx.model());
        self.selection_asks.frame(cx);
        let split = cx.model().split;
        self.classic.stack_split = Some((split.split_size, split.max_split_size));
        self.refresh_classic(cx);
        let chat = cx.hud().chat_focus_view(cx.model());
        self.classic.chat_target = chat.target.map(|target| (ObjectId(target.id), target.name));
        self.classic.chat_focus = Some((u8::try_from(chat.focus).unwrap_or(0), chat.selectable));
        let transient = std::mem::take(&mut cx.hud_mut().classic_panels().transient);
        for (text, feedback) in transient {
            if let Some(sound) = self.present_feedback(&text, feedback, now.0) {
                cx.play_sounds(vec![sound]);
            }
        }
        self.deliver_power_bar_notices(notices.power_bar);
        // The game window's status line: the latest default-type line that arrived in a frame in
        // which the game routed text. The classic status area is shown when the stretched
        // interface is tall enough.
        let default_lines = std::mem::take(&mut cx.hud_mut().classic_panels().default_lines);
        let minigame_lines = cx.hud().stats.minigame_lines;
        if minigame_lines != self.minigame_lines_seen {
            self.minigame_lines_seen = minigame_lines;
            if let Some(last) = default_lines.last() {
                self.game_info.clone_from(last);
            }
        }
        self.classic.game_status = if self.game_status_area {
            self.game_info.clone()
        } else {
            String::new()
        };
        for notice in notices.salvage {
            // Using a salvaging tool opens the salvage window on it; the window then takes the
            // notice, as it takes the items added and removed.
            if let dereth_client_contract::panels::salvage::SalvageNotice::Open(tool) = notice {
                self.panel_actions.push(PanelAction::OpenObject {
                    id: "salvage".into(),
                    object: tool,
                });
            }
            self.panel_events
                .push(("salvage".into(), ControlEvent::Salvage(notice)));
        }
        if !notices.slumlord_range_exits.is_empty() {
            self.close_panels.push("maintenance".into());
        }
        if !notices.book_range_exits.is_empty() {
            self.close_panels.push("book".into());
        }
        for item in notices.trade_for_dummies {
            self.panel_events.push((
                "trade".into(),
                ControlEvent::Drop {
                    id: "offer".into(),
                    payload: DragPayload::Object(item),
                    slot: 0,
                },
            ));
        }
        if self.social_pick && !cx.looking_for_object() {
            if let Some((origin, _)) = self.pending_social.take() {
                let id = cx.found_object();
                self.callbacks
                    .push((origin, ControlEvent::WorldTarget((id.0 != 0).then_some(id))));
            }
            self.social_pick = false;
        }
        // The dialog service's answers for a panel: the house payment's goes to its window.
        for request in std::mem::take(&mut self.dialogs.delivered) {
            if let UiRequest::HousePaymentConfirmationAnswer { rent, confirmed } = request {
                self.panel_events.push((
                    "maintenance".into(),
                    ControlEvent::HousePaymentConfirmation { rent, confirmed },
                ));
            } else {
                self.desktop.requests.push(request);
            }
        }
        deliver_welcome(&mut self.welcome_due, &mut self.classic.chat);
        let map_allowed = self.map_allowed(cx);
        let pointer = cx
            .last_cursor()
            .map(|(x, y)| (to_i32_f64(x), to_i32_f64(y)));
        {
            let view = cx.hud().view(cx.objects());
            if let Some(bindings) = &mut self.bindings {
                if bindings.set_era(view.era_features()) {
                    self.keyboard = bindings.snapshot();
                }
            }
            let context = Context {
                resources: &self.resources,
                layout: self.desktop.layout(),
                now,
                game: &view,
                pregame: cx.pregame(),
                keyboard: &self.keyboard,
                settings: &self.settings,
                map_teleport_allowed: map_allowed,
                classic: &self.classic,
            };
            if let Some(size) = self.pending_size.take() {
                self.desktop.resize(size, &context);
            }
            // Windows the game closes are taken down without their close button's request (a
            // container's close would use the container again and reopen it).
            for id in std::mem::take(&mut self.close_panels) {
                self.desktop.remove_visual(&id, &context);
            }
            for (id, open) in std::mem::take(&mut self.page_requests) {
                if open {
                    self.desktop.open(&id, &context);
                } else if self.desktop.is_open(&id) {
                    self.desktop.close(&id, &context);
                }
            }
            // A notice over the side column brings the side panel back (on the inventory) when
            // it was closed; the inventory stays when the notice goes.
            if self.last_in_world
                && self.desktop.side_notice_showing()
                && self.desktop.active_regions().0.is_empty()
            {
                self.desktop.open("inventory", &context);
            }
            if let Some(object) = self.examine_open.take() {
                self.desktop.open_object("examine", object, &context);
            }
            // A book opens each time the server opens it; the vendor and trade windows show while
            // the game holds an open shop or trade.
            if self.last_in_world {
                if let Some(book) = context.game.open_book() {
                    if self.book_opening != Some(book.opening) || !self.desktop.is_open("book") {
                        self.book_opening = Some(book.opening);
                        self.desktop.open_object("book", book.book_id, &context);
                    }
                } else if self.desktop.is_open("book") {
                    self.desktop.remove_visual("book", &context);
                }
                self.desktop.close_what_the_world_lacks(&context);
                open_house_profile(&mut self.desktop, &mut self.house_profile_seen, &context);
                let salvage = context.game.salvage_list();
                match (
                    salvage.visible,
                    salvage.tool,
                    self.desktop.is_open("salvage"),
                ) {
                    (true, Some(tool), false) => {
                        self.desktop.open_object("salvage", tool, &context)
                    }
                    (false, _, true) => self.desktop.remove_visual("salvage", &context),
                    _ => {}
                }
                let shop = context.game.shop();
                match (shop.open, shop.vendor, self.desktop.is_open("vendor")) {
                    (true, Some(vendor), false) => {
                        self.desktop.open_object("vendor", vendor, &context);
                    }
                    (false, _, true) => self.desktop.remove_visual("vendor", &context),
                    _ => {}
                }
                let trade = context.game.trade();
                match (trade.open, trade.partner, self.desktop.is_open("trade")) {
                    (true, Some(partner), false) => {
                        self.desktop.open_object("trade", partner, &context);
                    }
                    (false, _, true) => self.desktop.remove_visual("trade", &context),
                    _ => {}
                }
            }
            self.desktop
                .apply(0, std::mem::take(&mut self.panel_actions), &context);
            for (origin, event) in std::mem::take(&mut self.callbacks) {
                self.desktop.dispatch(origin, event, &context);
            }
            for (id, event) in std::mem::take(&mut self.panel_events) {
                self.desktop.dispatch_panel(&id, event, &context);
            }
            if in_world != self.last_in_world {
                self.preview_held = None;
                self.dialogs.generation += 1;
                self.desktop.close_all(&context);
                self.desktop
                    .open(if in_world { "hud" } else { "login" }, &context);
                // Configure Keyboard left the world for the key page: it opens now, on the
                // character screen, as the screen's own keyboard button opens it. A leave that
                // did not come of it (the asking was long ago) opens nothing.
                if let Some(asked) = self.keyboard_on_leaving.take() {
                    if !in_world && now.0 - asked < KEYBOARD_ON_LEAVING_WAIT {
                        self.desktop.dispatch_panel(
                            "login",
                            ControlEvent::Activate("keyboard".into()),
                            &context,
                        );
                    }
                }
                // The side panel shows the inventory when a character enters the world.
                if in_world {
                    self.desktop.open("inventory", &context);
                    self.welcome_due = true;
                }
                self.last_in_world = in_world;
            }
            self.desktop.drag_over(pointer, &context);
            self.desktop.tick_controls(now.0, &context);
            self.desktop.tick(&context);
            self.hovered_control = pointer.and_then(|(x, y)| {
                let hover = self.desktop.hover_at(x, y, &context);
                let over_a_panel = self.desktop.pointer_over_panel(x, y);
                hover.filter(|_| over_a_panel)
            });
            if self.last_in_world {
                let load = context.game.load().unwrap_or(0.0);
                if let Some(line) = self.encumbrance.line(load, now.0) {
                    self.overlay.message(line, false, false, now.0);
                }
            }
            // The combat bar shows in melee and missile combat, unless the "advanced combat
            // interface" character option hides it.
            let advanced_combat = self.classic.advanced_combat_ui();
            if self.last_in_world {
                match context.game.combat_mode() {
                    2 | 4 if advanced_combat => {
                        self.desktop.close("combat", &context);
                        self.desktop.close("spell-favorites", &context);
                    }
                    2 | 4 => {
                        self.desktop.close("spell-favorites", &context);
                        if !self.desktop.is_open("combat") {
                            self.desktop.open("combat", &context);
                        }
                    }
                    8 => {
                        self.desktop.close("combat", &context);
                        if !self.desktop.is_open("spell-favorites") {
                            self.desktop.open("spell-favorites", &context);
                        }
                    }
                    _ => {
                        self.desktop.close("combat", &context);
                        self.desktop.close("spell-favorites", &context);
                    }
                }
            }
            for name in std::mem::take(&mut self.ui_actions) {
                self.desktop
                    .dispatch_panel("hud", ControlEvent::Action(name), &context);
            }
            if let Some(name) = self.pending_tell.take() {
                self.desktop.requests.push(UiRequest::StartTell { name });
            }
        }
        if let Some(update) = self.pending_chat_entry.take() {
            self.apply_chat_entry(cx, update);
        }
        self.carry_out_chat_entries(cx, now);
        self.process_inputs(cx, now, in_world);
        self.carry_out_requests(cx, now);
    }
    /// Process queued device events in arrival order, including world interception before
    /// window dispatch. A following host key sees the focus established by an earlier click.
    fn process_inputs<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        now: dereth_primitives::LocalTime,
        in_world: bool,
    ) {
        let map_allowed = self.map_allowed(cx);
        let armed = cx.target_mode() != dereth_client_runtime::interaction::TargetMode::None;
        let mut pointer_events = Vec::new();
        let mut paper_doll_clicks = Vec::new();
        {
            // A left click on a panel while a targeting cursor is armed acts with it (the item
            // clicked is the target) and then ends it, as a click in the world does; a right
            // click neither acts nor ends it.
            for input in std::mem::take(&mut self.inputs) {
                let doll_drag = match input {
                    Input::PointerMove { .. } => take_preview_drag(&mut self.preview_held, &input)
                        .and_then(|(origin, preview, px, py)| {
                            self.preview_click = None;
                            let store = std::sync::Arc::clone(cx.store());
                            match self
                                .previews
                                .pick(cx.present_mut(), &store, &preview, px, py)
                            {
                                Ok(hit) => hit.map(|hit| (origin, hit.equipment_mask)),
                                Err(error) => {
                                    self.errors.push(error);
                                    None
                                }
                            }
                        }),
                    Input::PointerDown { x, y } => {
                        self.preview_held = (!armed
                            && !self.desktop.modal_open()
                            && self.desktop.drag_payload.is_none()
                            && self.desktop.item_at(x, y).is_none()
                            && !self.desktop.overlay_at(x, y))
                        .then(|| {
                            self.desktop
                                .previews
                                .iter()
                                .enumerate()
                                .rev()
                                .find(|(_, p)| {
                                    p.kind == PreviewKind::PaperDoll && p.rect.contains(x, y)
                                })
                                .map(|(index, p)| {
                                    (self.desktop.preview_owners[index], p.clone(), x, y)
                                })
                        })
                        .flatten();
                        None
                    }
                    Input::PointerUp { .. } | Input::Cancel | Input::RightClick { .. } => {
                        self.preview_held = None;
                        None
                    }
                    _ => None,
                };
                // A quantity the stack box handed over earlier in this batch is the one this input
                // acts on. The windows' requests are carried out when the frame ends, so a press
                // that takes the caret out of the box and a release on Buy that land in one frame
                // would otherwise buy with the quantity from before the box let it go.
                if let Some(split) = latest_stack_split(&self.desktop.requests) {
                    self.classic.stack_split = Some(split);
                }
                let view = cx.hud().view(cx.objects());
                let context = Context {
                    resources: &self.resources,
                    layout: self.desktop.layout(),
                    now,
                    game: &view,
                    pregame: cx.pregame(),
                    keyboard: &self.keyboard,
                    settings: &self.settings,
                    map_teleport_allowed: map_allowed,
                    classic: &self.classic,
                };

                if let Some((origin, equipment_mask)) = doll_drag {
                    self.desktop.release_pointer(&context);
                    self.desktop.dispatch(
                        origin,
                        ControlEvent::PreviewDrag { equipment_mask },
                        &context,
                    );
                }

                // Escape, with no dialog up and no text being typed, first closes what a page
                // has open over itself (the paper doll's accessories), then ends a targeting
                // cursor, then clears the selection, and only then closes pages.
                if matches!(
                    input,
                    Input::Key {
                        key: crate::widgets::Key::Escape,
                        ..
                    }
                ) && in_world
                    && !self.desktop.modal_open()
                    && !self.desktop.editing()
                    && self.desktop.drag_payload.is_none()
                {
                    if self.desktop.dismiss(&context) {
                        continue;
                    }
                    match escape_step(armed, context.game.selected_object().is_some()) {
                        EscapeStep::EndTargeting => {
                            self.leave_target_after_click = true;
                            continue;
                        }
                        EscapeStep::ClearSelection => {
                            self.desktop
                                .requests
                                .push(UiRequest::Select(dereth_primitives::ObjectId(0)));
                            continue;
                        }
                        EscapeStep::ClosePages => {}
                    }
                }
                if armed {
                    if let Input::PointerUp { x, y } = input {
                        if leaves_target(armed, self.desktop.pointer_over_panel(x, y)) {
                            self.leave_target_after_click = true;
                        }
                    }
                }
                let click = match input {
                    Input::PointerUp { x, y } => Some((x, y, false)),
                    Input::RightClick { x, y } => Some((x, y, true)),
                    _ => None,
                };
                // A click on the paper doll picks from the model, unless it is on an item slot
                // beside the doll or on something lying over it (the accessories): that
                // control's own press and release stay together.
                if !self.desktop.modal_open() && self.desktop.drag_payload.is_none() {
                    if let Some((x, y, right_click)) = click.filter(|&(x, y, _)| {
                        self.desktop.item_at(x, y).is_none() && !self.desktop.overlay_at(x, y)
                    }) {
                        if let Some((index, preview)) = self
                            .desktop
                            .previews
                            .iter()
                            .enumerate()
                            .rev()
                            .find(|(_, p)| {
                                p.kind == PreviewKind::PaperDoll && p.rect.contains(x, y)
                            })
                        {
                            let origin = self.desktop.preview_owners[index];
                            let double_click = !right_click
                                && self.preview_click.is_some_and(|(token, px, py, t)| {
                                    token == origin
                                        && (x - px).abs() + (y - py).abs() < 4
                                        && crate::clock::milliseconds(now, t) < 500
                                });
                            self.preview_click =
                                (!right_click && !double_click).then_some((origin, x, y, now));
                            paper_doll_clicks.push((
                                origin,
                                preview.clone(),
                                x,
                                y,
                                right_click,
                                double_click,
                            ));
                            // The release is the doll's, so the press's hold on its window ends
                            // here: the next press goes where it lands.
                            self.desktop.release_pointer(&context);
                            continue;
                        }
                    }
                }
                if in_world {
                    // A press on an object in the world and a move past the drag distance picks
                    // the object up on the pointer, to be dropped on the backpack or a pack.
                    match input {
                        Input::PointerDown { x, y }
                            if !self.desktop.pointer_over_panel(x, y)
                                && self.desktop.drag_payload.is_none() =>
                        {
                            self.world_held = Some((x, y));
                        }
                        Input::PointerUp { .. } => self.world_held = None,
                        Input::PointerMove { x, y } => {
                            if self.steering.active() {
                                let run = cx.model().player_system.options.toggle_run();
                                let view = self.desktop.game_rect();
                                let steer = self.steering.moved(view, x, y, run);
                                self.actions.extend(steer);
                            }
                            if let Some((px, py)) = self.world_held {
                                if (x - px).abs().max((y - py).abs()) >= WORLD_DRAG_DISTANCE {
                                    self.world_held = None;
                                    let pressed =
                                        (!cx.looking_for_object()).then(|| cx.found_object());
                                    if let Some(object) =
                                        pressed.and_then(|id| world_drag_object(cx.model(), id))
                                    {
                                        self.desktop.drag_payload =
                                            Some(crate::panels::DragPayload::Object(object));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    let mouse = match input {
                        // A second press close by and soon after is a double click, which uses.
                        Input::PointerDown { x, y } if !self.desktop.pointer_over_panel(x, y) => {
                            let double = world_double_click(self.world_press, x, y, now);
                            self.world_press = (!double).then_some((x, y, now));
                            Some((if double { 0x0A } else { 7 }, true, x, y))
                        }
                        Input::PointerDown { x, y } => Some((7, true, x, y)),
                        Input::PointerUp { x, y } => Some((7, false, x, y)),
                        Input::RightClick { x, y } => Some((8, true, x, y)),
                        _ => None,
                    };
                    if let Some((action, start, x, y)) = mouse.filter(|(_, _, x, y)| {
                        self.desktop.drag_payload.is_none()
                            && !self.desktop.pointer_over_panel(*x, *y)
                    }) {
                        pointer_events.push(dereth_client_runtime::interaction::UiMouseEvent {
                            action,
                            start,
                            x,
                            y,
                            over: None,
                        });
                        if start && action == 7 && self.pending_social.is_some() {
                            self.social_pick = true;
                        }
                        // A release in the world ends any press a window was holding on to, so
                        // no window keeps the pointer after the button is up.
                        if !start {
                            self.desktop.release_pointer(&context);
                        }
                        continue;
                    }
                }
                self.desktop.input(input, &context);
                self.desktop.finish_chat_focus(&context);
                self.carry_out_chat_entries(cx, now);
            }
        }
        for event in pointer_events {
            cx.pointer(event);
        }
        for (origin, preview, x, y, right_click, double_click) in paper_doll_clicks {
            let store = std::sync::Arc::clone(cx.store());
            match self.previews.pick(cx.present_mut(), &store, &preview, x, y) {
                Ok(hit) => {
                    let (object_index, part_index, equipment_mask) =
                        hit.map_or((u32::MAX, u32::MAX, 0), |h| {
                            (
                                u32_from(h.object_index),
                                h.part_index as u32,
                                h.equipment_mask,
                            )
                        });
                    self.callbacks.push((
                        origin,
                        ControlEvent::PreviewHit {
                            object_index,
                            part_index,
                            equipment_mask,
                            right_click,
                            double_click,
                        },
                    ));
                }
                Err(e) => self.errors.push(e),
            }
        }
    }
    pub fn apply_chat_entry<S: Host>(
        &mut self,
        cx: &Cx<'_, S>,
        update: dereth_client_contract::chat::entry::EntryUpdate,
    ) {
        if update.window != dereth_client_contract::chat::interface::window::MAIN {
            return;
        }
        if !self.desktop.is_open("hud") {
            self.pending_chat_entry = Some(update);
            return;
        }
        let view = cx.hud().view(cx.objects());
        let context = Context {
            resources: &self.resources,
            layout: self.desktop.layout(),
            now: dereth_primitives::LocalTime(cx.now()),
            game: &view,
            pregame: cx.pregame(),
            keyboard: &self.keyboard,
            settings: &self.settings,
            map_teleport_allowed: false,
            classic: &self.classic,
        };
        self.desktop.apply_chat_entry(update, &context);
    }

    /// Chat edits finish between input events; unrelated requests retain their existing queue.
    fn carry_out_chat_entries<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        now: dereth_primitives::LocalTime,
    ) {
        let mut retained = Vec::new();
        for request in std::mem::take(&mut self.desktop.requests) {
            if matches!(
                request,
                UiRequest::ChatEntry { .. }
                    | UiRequest::ChatLine { .. }
                    | UiRequest::StartTell { .. }
                    | UiRequest::SetTalkFocus { .. }
            ) {
                retained.extend(cx.run_request(request, now, &mut |_, _| false));
                for update in cx.take_chat_entry_updates() {
                    self.apply_chat_entry(cx, update);
                }
            } else {
                retained.push(request);
            }
        }
        self.desktop.requests = retained;
    }

    /// What the classic windows asked for this frame, carried out: the session's asks, then each
    /// request through the runtime's owners, then the host actions.
    fn carry_out_requests<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        now: dereth_primitives::LocalTime,
    ) {
        let mut requests = std::mem::take(&mut self.desktop.requests);
        // Whatever carried out a targeted use (a click, a number key, the radar, the paper
        // doll), the targeting cursor ends with it.
        let completed_target = requests
            .iter()
            .any(|r| matches!(r, UiRequest::ExecuteTargetItem(_)));
        if std::mem::take(&mut self.leave_target_after_click) || completed_target {
            requests.push(UiRequest::SetTargetMode(
                dereth_client_contract::view::TargetMode::None,
            ));
        }
        if let Some(split) = latest_stack_split(&requests) {
            self.classic.stack_split = Some(split);
        }
        let mut unowned = Vec::new();
        for request in requests {
            // The character screens' session operations are the runtime's.
            let request = match request {
                UiRequest::CharacterAction(action) => {
                    cx.run_character_actions(vec![action]);
                    continue;
                }
                UiRequest::CharGenAction(action) => {
                    cx.run_chargen_actions(vec![action]);
                    continue;
                }
                // Leave World: the character session ends and the character list returns.
                UiRequest::EndCharacterSession { .. } => {
                    cx.log_off_character();
                    continue;
                }
                other => other,
            };
            // The interface choice is the option store's, as the retail Options page writes it;
            // the shell follows it on the next frame. The classic interface's own options are
            // the store's too.
            if let UiRequest::SetPreference(name, value) = &request {
                if *name == dereth_client_contract::options::interface::INTERFACE
                    || dereth_client_contract::options::classic::NAMES.contains(name)
                {
                    let _ = dereth_client_contract::options::store::set_value(name, value.clone());
                }
            }
            let used = match &request {
                UiRequest::Use(id) => Some(*id),
                _ => None,
            };
            let mut answer = |_, _| false;
            // What no owner here took (an option's preference for the scene, the camera or the
            // display, above all) goes on to the frame's own owners, as the other interface's
            // requests do.
            unowned.extend(cx.run_request(request, now, &mut answer));
            for update in cx.take_chat_entry_updates() {
                self.apply_chat_entry(cx, update);
            }
            cx.deliver_selection_notices(now);
            if let Some(automatic) =
                used.and_then(|id| crate::keyboard_runtime::auto_shortcut_after_use(cx.model(), id))
            {
                unowned.extend(cx.run_request(automatic, now, &mut |_, _| false));
            }
        }
        if !unowned.is_empty() {
            cx.queue(Vec::new(), unowned);
        }
        let origins = std::mem::take(&mut self.desktop.host_origins);
        for (origin, action) in origins
            .into_iter()
            .zip(std::mem::take(&mut self.desktop.host_actions))
        {
            // A request from the interface that cannot be carried out is reported, not fatal.
            if let Err(e) = self.host_action(cx, origin, action) {
                self.desktop
                    .show_dialog("host-action-error".into(), e, vec![], vec![]);
                self.desktop
                    .set_dialog_labels("host-action-error", "OK".into(), None);
            }
        }
    }
    /// The selection indicator (the "vivid targeting" character option, on by default): four
    /// corner marks around the selected object, or an arrow at the viewport's edge pointing to it
    /// when it is out of view. `project` is where the shell's drawn world puts an object.
    pub fn draw_world_target<S: Host>(
        &mut self,
        cx: &mut Cx<'_, S>,
        project: &dyn Fn(ObjectId) -> Option<dereth_client_contract::target::Projection>,
    ) {
        self.target_commands.clear();
        let vivid = cx.model().player_system.options.options & 0x8000 != 0;
        // Yourself, what you own and anything in a container have no place in the world to mark.
        let target = world_object(cx.model());
        if let (true, true, Some(selected)) = (self.last_in_world, vivid, target) {
            let r = self.desktop.game_rect();
            let projection = project(selected);
            let colour = cx
                .hud()
                .radar
                .iter()
                .find(|e| e.id == selected)
                .map_or(3, crate::panels::hud::blip_color);
            self.target_commands = crate::world_overlay::target_marks(projection, r, colour);
        }
        // The shared selection blink belongs to the other interface; this one flashes its own.
        drop(cx.take_selection_lighting());
        let now = cx.now();
        for selected in self.flash_notices.drain(..) {
            self.overlay.flash(selected, now);
        }
        if self.last_in_world {
            self.overlay.sync_selection(cx.model().selected, now);
            // Display Tooltips off: no name or hint of what is under the pointer.
            let tooltips = cx
                .model()
                .player_system
                .options
                .get(dereth_client_model::player::option::SHOW_TOOLTIPS);
            let found = cx
                .last_cursor()
                .and_then(|(x, y)| {
                    let (x, y) = (to_i32_f64(x), to_i32_f64(y));
                    if self.desktop.pointer_over_panel(x, y) {
                        // An item in a window names itself as it does in the world.
                        self.desktop.item_at(x, y)
                    } else {
                        self.desktop
                            .game_rect()
                            .contains(x, y)
                            .then(|| cx.found_object())
                    }
                })
                .filter(|id| id.0 != 0)
                .filter(|_| tooltips);
            let control = self.hovered_control.clone().filter(|_| tooltips);
            // The lines go from one hover to the next, so what is leaving goes first.
            if control.is_none() {
                self.overlay.hover_control(None, now);
            }
            self.overlay
                .hover(cx.model(), found.filter(|_| control.is_none()), now);
            if control.is_some() {
                self.overlay.hover_control(control, now);
            }
            self.overlay.tick(now);
        }
        for change in self.overlay.drain_lighting() {
            use crate::world_overlay::LightingChange;
            use dereth_animation::parts::LightingMode;
            let (object, mode) = match change {
                LightingChange::Restore(id) => (id, LightingMode::Restore),
                LightingChange::Set {
                    object, minimum, ..
                } => (
                    object,
                    if minimum > 0.0 {
                        LightingMode::High
                    } else {
                        LightingMode::Low
                    },
                ),
            };
            cx.light_object(object, mode);
        }
    }
    pub fn update_cursor<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        self.cursor_commands.clear();
        self.system_pointer = None;
        if cx.mouse_look() {
            return;
        }
        let Some((x, y)) = cx.last_cursor() else {
            return;
        };
        let (x, y) = (to_i32_f64(x), to_i32_f64(y));
        let found = self.desktop.item_at(x, y).unwrap_or_else(|| {
            if self.desktop.pointer_over_panel(x, y) {
                ObjectId(0)
            } else {
                cx.found_object()
            }
        });
        let view = cx.hud().view(cx.objects());
        if let Some(payload) = &self.desktop.drag_payload {
            match payload {
                DragPayload::Object(id) | DragPayload::Shortcut { object: id, .. } => {
                    if let Some(decoration) = view.slot_decoration(*id) {
                        self.cursor_commands.push(crate::Command::ItemIcon {
                            recipe: crate::item_art::recipe(
                                &decoration,
                                crate::item_art::Surface::Drag,
                            ),
                            x,
                            y,
                            width: 32,
                            height: 32,
                            clip: None,
                        });
                        return;
                    }
                }
                DragPayload::Spell(id) => {
                    if let Some(spell) = view.spell(*id) {
                        if let Some(icon) = spell.icon {
                            self.cursor_commands.push(crate::Command::SpellIcon {
                                transparent: true,
                                icon: icon.0,
                                power: spell.icon_power,
                                bitfield: spell.bitfield,
                                x,
                                y,
                                width: 32,
                                height: 32,
                                clip: None,
                            });
                            return;
                        }
                    }
                }
                DragPayload::Text(_) => {}
            }
        }
        let world = cx.model();
        let art = if self.last_in_world {
            crate::cursor::resolve(crate::cursor::CursorInput {
                mode: self.classic.cursor_mode,
                combat_mode: world.combat.combat_mode as u32,
                alternate: cx.busy_count() > 0,
                hovered: found.0 != 0,
                target_valid: world.target_compatible_with_object(found, world.targeting_object),
            })
        } else {
            Some(crate::cursor::pregame())
        };
        // The pointer is the window system's, as the other interface's is: it follows the mouse
        // at the system's rate, not a frame behind it.
        self.system_pointer =
            if let Some(crate::Command::Image { did, .. }) = self.desktop.pointer_art(x, y) {
                u32::from_str_radix(&did, 16)
                    .ok()
                    .map(|did| crate::cursor::SystemPointer {
                        did,
                        hot_x: 0,
                        hot_y: 0,
                        keyed: false,
                    })
            } else {
                art.map(crate::cursor::SystemPointer::of)
            };
    }
    /// The pointer the window system should show, as [`Self::update_cursor`] chose it; `None`
    /// hides the system's pointer.
    #[must_use]
    pub fn system_pointer(&self) -> Option<crate::cursor::SystemPointer> {
        self.system_pointer
    }
    /// The pixels of `pointer` for the window system: its width, its height and its blue, green,
    /// red and alpha pixels. `None` when the early portal has no such image.
    #[must_use]
    pub fn system_pointer_pixels(
        &self,
        pointer: crate::cursor::SystemPointer,
    ) -> Option<(u32, u32, Vec<[u8; 4]>)> {
        let image = self.resources.art.as_ref()?.image(pointer.did)?;
        Some((
            image.width,
            image.height,
            crate::cursor::pointer_pixels(&image.rgba, pointer.keyed),
        ))
    }
    /// Build this frame's overlay, outside the frame bracket: the windows, the world overlay, the
    /// target marks and a dragged icon, with the previews and the portal swirl in their places.
    pub fn compose_ui<S: Host>(&mut self, cx: &mut Cx<'_, S>) {
        let sounds = std::mem::take(&mut self.desktop.sounds);
        if self.settings.interface && !sounds.is_empty() {
            cx.play_sounds(
                sounds
                    .into_iter()
                    .map(|sound| UiRequest::PlaySound {
                        file: DataId(0x2000004b),
                        sound_type: sound,
                    })
                    .collect(),
            );
        }
        let idle = cx.model().request_lock.is_idle() && !cx.model().combat.attack_in_progress;
        let cursor = cx
            .last_cursor()
            .map(|(x, y)| (to_i32_f64(x), to_i32_f64(y)));
        self.desktop
            .update_drag_preview(&cx.hud().view(cx.objects()), cursor, idle);
        self.screen = self.desktop.screen();
        if self.last_in_world {
            self.screen.commands.extend(self.overlay.commands_at(
                self.desktop.game_rect(),
                !self.desktop.active_regions().0.is_empty(),
                crate::keyboard_runtime::stretch_ui(),
                |text| {
                    self.resources
                        .fonts
                        .text_width(crate::world_overlay::FONT, text)
                        .unwrap_or(0)
                },
            ));
        }
        self.screen.commands.extend(self.target_commands.clone());
        self.screen.commands.extend(self.cursor_commands.clone());
        let previews = self.desktop.previews.clone();
        if let Err(e) = self.previews.prepare(cx, &previews) {
            self.errors.push(e);
        }
        let portal = self.portal_rect.take();
        let size = cx.present().size();
        let store = std::sync::Arc::clone(cx.store());
        let shown = self.previews.shown().to_vec();
        let modal_at = self.desktop.modal_at;
        // The pointer is the last thing drawn.
        let pointer_at = self
            .screen
            .commands
            .len()
            .saturating_sub(self.cursor_commands.len());
        if let Some(canvas) = &mut self.canvas {
            canvas.resize(size);
            canvas.split_at(Some(modal_at));
            canvas.pointer_at(Some(pointer_at));
            if let Err(e) = canvas.load_runtime_images(&self.screen, &store) {
                self.errors.push(e.to_string());
                return;
            }
            let space_of = |index: usize| {
                let preview = previews.get(index)?;
                let (space, rect) = shown.iter().find(|(_, r)| *r == preview.rect)?;
                Some((*space, [rect.x, rect.y, rect.w, rect.h]))
            };
            if let Err(e) = canvas.compose(cx.present_mut(), &self.screen, &space_of) {
                self.errors.push(e.to_string());
            }
            if let Some(r) = portal {
                canvas.prepend_preview(
                    dereth_client_contract::overlay::PreviewSpace::Portal,
                    [r.x, r.y, r.w, r.h],
                );
            }
        }
    }
    /// Draw the overlay [`Self::compose_ui`] built, inside the frame bracket.
    ///
    /// # Errors
    /// Whatever the device answers.
    pub fn draw_ui(
        &mut self,
        present: &mut dyn Presentation,
    ) -> Result<(), dereth_client_runtime::present::PresentError> {
        if let Some(canvas) = &self.canvas {
            present.draw_overlay(canvas.items())?;
        }
        Ok(())
    }

    /// [`Self::draw_ui`] with `under` drawn under everything of this interface's (over the game
    /// view, under its panels and windows: labels standing in the world), `between` over its
    /// windows and under its modal box and what stands over that (the world's names, the target
    /// and the pointer): where a layer of windows from elsewhere stands; and `over` over all of
    /// it but the pointer: the client's own question.
    ///
    /// # Errors
    /// Whatever the device answers.
    pub fn draw_ui_with(
        &mut self,
        present: &mut dyn Presentation,
        under: &[dereth_client_contract::overlay::OverlayItem],
        between: &[dereth_client_contract::overlay::OverlayItem],
        over: &[dereth_client_contract::overlay::OverlayItem],
    ) -> Result<(), dereth_client_runtime::present::PresentError> {
        let (items, at, pointer) = match &self.canvas {
            Some(canvas) => {
                let items = canvas.items();
                (items, canvas.split(), canvas.pointer())
            }
            None => (&[][..], None, None),
        };
        let all = stack_overlay(items, at, pointer, under, between, over);
        if all.is_empty() {
            return Ok(());
        }
        present.draw_overlay(&all)
    }

    /// Where this frame's items of the modal box and of the pointer start, among how many: what is
    /// drawn here from elsewhere stands at those marks.
    #[must_use]
    pub fn overlay_marks(&self) -> Option<(Option<usize>, Option<usize>, usize)> {
        let canvas = self.canvas.as_ref()?;
        Some((canvas.split(), canvas.pointer(), canvas.items().len()))
    }

    /// Whether this interface's modal box is up: nothing under it takes the pointer.
    #[must_use]
    pub fn modal_up(&self) -> bool {
        self.desktop.modal_up()
    }

    /// The radar's middle and its radius to the rim, in screen pixels, while the game screen shows
    /// it.
    #[must_use]
    pub fn radar_area(&self) -> Option<((f32, f32), f32)> {
        let r = self.radar_box()?;
        let radius = if r.w == 80 { 32.0 } else { 50.0 };
        #[allow(clippy::cast_precision_loss)]
        Some((((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32), radius))
    }

    /// The radar on the screen, in pixels (x, y, width, height), while the game screen shows it.
    #[must_use]
    pub fn radar_rect(&self) -> Option<[i32; 4]> {
        self.radar_box().map(|r| [r.x, r.y, r.w, r.h])
    }

    fn radar_box(&self) -> Option<crate::widgets::Rect> {
        if !self.last_in_world {
            return None;
        }
        let (w, h) = self.desktop.layout().size;
        Some(crate::panels::hud::radar_rect(
            i32::try_from(w).unwrap_or(800),
            i32::try_from(h).unwrap_or(600),
            self.classic.stretched(),
            !self.classic.active_right.is_empty(),
        ))
    }

    /// The game's panels the plugins hide this frame, by the names plugins give them: each with a
    /// counterpart here ([`crate::desktop::retail_ui_counterpart`]) is neither drawn nor takes the
    /// pointer while it is hidden.
    pub fn set_retail_hidden(&mut self, hidden: &[&str]) {
        let hidden: std::collections::BTreeSet<String> = hidden
            .iter()
            .filter(|p| crate::desktop::retail_ui_counterpart(p))
            .map(|p| (*p).to_owned())
            .collect();
        if hidden != self.classic.retail_hidden {
            self.classic.retail_hidden.clone_from(&hidden);
            self.desktop.set_retail_hidden(hidden);
        }
    }

    /// The game's pages plugins may open (`retail_ui.open`), each with whether it is open: those
    /// this interface has, as its panels.
    #[must_use]
    pub fn retail_pages(&self) -> Vec<(String, bool)> {
        RETAIL_PAGES
            .iter()
            .map(|(page, id)| ((*page).to_owned(), self.desktop.is_open(id)))
            .collect()
    }

    /// A plugin opens or closes one of the game's pages, at the next pass, as the player's own
    /// key or button would. A page this interface doesn't have is left alone.
    pub fn set_retail_page(&mut self, page: &str, open: bool) {
        if let Some((_, id)) = RETAIL_PAGES.iter().find(|(p, _)| *p == page) {
            self.page_requests.push(((*id).to_owned(), open));
        }
    }

    /// Where coordinates north and east fall on screen on the map page's map, while it shows,
    /// `frame` of the world where it shows only part of it.
    #[must_use]
    pub fn map_point(
        &self,
        frame: Option<dereth_client_contract::panels::map::MapFrame>,
        north: f64,
        east: f64,
    ) -> Option<(i32, i32)> {
        self.desktop.map_point(frame, north, east)
    }

    /// Where on screen the map page's map shows the world, while it does, and whether the pointer
    /// is over it ([`crate::desktop::Desktop::map_land`]).
    #[must_use]
    pub fn map_land(&self, pointer: (i32, i32)) -> Option<((i32, i32, i32, i32), bool)> {
        self.desktop.map_land(pointer)
    }

    /// The presses on the map page's map since the last call: the place under the pointer, the
    /// button and the modifiers held, for the plugins listening.
    pub fn take_map_clicks(&mut self) -> Vec<dereth_client_contract::panels::map::MapClick> {
        std::mem::take(&mut self.map_clicks)
    }

    /// The game object the pointer carries, picked up from a window or the world, or none.
    #[must_use]
    pub fn carried(&self) -> Option<dereth_primitives::ObjectId> {
        match self.desktop.drag_payload {
            Some(crate::panels::DragPayload::Object(id)) => Some(id),
            _ => None,
        }
    }

    /// Put `object` on the pointer, as a drag of it from a window does: the next release drops it
    /// where it lands.
    pub fn carry(&mut self, object: dereth_primitives::ObjectId) {
        self.desktop.drag_payload = Some(crate::panels::DragPayload::Object(object));
    }

    /// Something outside the interface takes what the pointer carries as the button is let go:
    /// the release drops it nowhere.
    pub fn carried_taken(&mut self) {
        self.desktop.taken_elsewhere = self.desktop.drag_payload.is_some();
    }
}

/// The game's pages, by the names plugins give them, and the panel each is here.
const RETAIL_PAGES: &[(&str, &str)] = &[
    ("inventory", "inventory"),
    ("character", "character-stats"),
    ("spellbook", "spellbook"),
    ("effects", "beneficial-effects"),
    ("map", "map"),
    ("social", "social"),
    ("fellowship", "fellowship"),
    ("quests", "contracts"),
    ("character_info", "character-info"),
    ("options", "options"),
];

fn names_of_own(name: &str) -> bool {
    dereth_client_contract::actions::names::DERETH_ACTION_NAMES
        .iter()
        .any(|(_, n)| *n == name)
}

fn is_ui_action(name: &str) -> bool {
    // This client's own actions (the performance panel's) are the game's, not a window's.
    if names_of_own(name) {
        return false;
    }
    name.starts_with("Toggle") && name.ends_with("Panel")
        || name.starts_with("SelectQuickSlot_")
        || matches!(
            name,
            "EnterChatMode"
                | "ToggleChatEntry"
                | "START_COMMAND"
                | "Reply"
                | "PatronReply"
                | "MonarchReply"
                | "TellSelected"
                | "SelectionSplitStack"
                | "ToggleHelp"
                | "LOGOUT"
        )
}

/// The quantity the stack box last handed over among `requests`, as `(split, max)`.
fn latest_stack_split(requests: &[UiRequest]) -> Option<(u32, u32)> {
    requests.iter().rev().find_map(|r| match r {
        UiRequest::StackSliderChanged { split, max } => Some((*split, *max)),
        _ => None,
    })
}

/// The actions this interface answers itself and the game is not to see: the shortcut bar's
/// keys, the help key, and this interface's cancel, repeat-message, trade and research keys.
fn is_interface_action(id: dereth_client_contract::actions::ActionId) -> bool {
    use dereth_client_contract::actions::{dereth as own, quickslot};
    quickslot::number(id).is_some()
        || matches!(
            id,
            quickslot::CREATE
                | own::CANCEL
                | own::REPEAT_LAST_MESSAGE
                | own::TOGGLE_TRADE_PANEL
                | own::TOGGLE_SPELL_RESEARCH_PANEL
        )
}

/// The player's stored field of view, in degrees, within the slider's range. Read from the store
/// and never from the scene, whose own is the angle worked out from it.
fn stored_field_of_view() -> f32 {
    use dereth_client_contract::options::{names::FIELD_OF_VIEW, sheet, store};
    let (least, most) = sheet::preference_range(FIELD_OF_VIEW);
    match store::inq_value(FIELD_OF_VIEW) {
        Some(dereth_client_contract::PrefValue::Float(v)) if v.is_finite() => v.clamp(least, most),
        _ => dereth_client_contract::camera::DEFAULT_FOV_DEGREES,
    }
}

/// The tallest the Field of View slider opens the classic view, bottom to top, in degrees. The
/// view beside an open panel is about square, and a window taller than it is wide makes it upright,
/// so the slider's far end would otherwise reach 180 degrees, which cannot be drawn.
const TALLEST_VIEW_DEGREES: f32 = 150.0;

/// The world view's field-of-view preference, in degrees, that gives the classic interface's
/// view: 90 degrees across the viewport's width with the player's `setting` at its default of 90,
/// and the angle up and down in proportion to the setting elsewhere, up to
/// [`TALLEST_VIEW_DEGREES`]. A view taller than that at the default stays as it is there. The
/// shared scene turns the preference into a vertical angle by dividing it by the viewport's aspect
/// less a tenth, so the preference is the wanted vertical angle times that divisor. In a window
/// wider than 16:9 both go by the width the viewport would have in a 16:9 one. `None` for an empty
/// viewport.
fn classic_field_of_view(
    window: (u32, u32),
    (width, height): (i32, i32),
    setting: f32,
) -> Option<f32> {
    use dereth_client_contract::camera::{width_at_16_9, DEFAULT_FOV_DEGREES, DEG_TO_RAD};
    if width <= 0 || height <= 0 {
        return None;
    }
    let view = (width.unsigned_abs(), height.unsigned_abs());
    #[allow(clippy::cast_precision_loss)]
    let aspect = width_at_16_9(window, view) / height as f32;
    let vertical = 2.0 * dereth_primitives::num::math::atanf(1.0 / aspect);
    let most = (TALLEST_VIEW_DEGREES * DEG_TO_RAD / vertical).max(1.0);
    let share = (setting / DEFAULT_FOV_DEGREES).min(most);
    Some(vertical * (aspect - 0.1) / DEG_TO_RAD * share)
}

#[cfg(test)]
mod field_of_view_tests {
    use super::{classic_field_of_view, TALLEST_VIEW_DEGREES};
    use crate::panels::hud::regions_stretched;
    use dereth_client_contract::camera::{
        world_fov_y, AspectPreference, DEG_TO_RAD, WIDEST_ULTRAWIDE_DEGREES,
    };
    use dereth_primitives::num::math::{atanf, tanf};

    /// Window sizes no wider than 16:9, upright ones among them.
    const WINDOWS: [(u32, u32); 7] = [
        (800, 600),
        (1024, 768),
        (1280, 1024),
        (1920, 1080),
        (2560, 1440),
        (1080, 1920),
        (1440, 2560),
    ];

    /// The classic views of a window: beside an open panel and over the whole width, with the short
    /// chat and the tall one.
    fn views((w, h): (u32, u32)) -> [(i32, i32); 4] {
        let [short, tall] = [false, true].map(|t| regions_stretched(w, h, false, t).world);
        let whole = w.cast_signed();
        [
            (short.w, short.h),
            (whole, short.h),
            (tall.w, tall.h),
            (whole, tall.h),
        ]
    }

    /// The angles the scene draws a view of a window with, in degrees: up and down, and across.
    #[allow(clippy::cast_precision_loss)] // pixels of a window
    fn drawn(window: (u32, u32), (w, h): (i32, i32), setting: f32) -> (f32, f32) {
        let held = classic_field_of_view(window, (w, h), setting).unwrap();
        let view = (w.unsigned_abs(), h.unsigned_abs());
        let up = world_fov_y(held * DEG_TO_RAD, AspectPreference::Normal, window, view);
        let across = 2.0 * atanf(tanf(up * 0.5) * (w as f32 / h as f32));
        (up / DEG_TO_RAD, across / DEG_TO_RAD)
    }

    /// Behaviour: options.client-page.the-classic-view-at-the-default-is-ninety-degrees-across
    #[test]
    #[allow(clippy::cast_precision_loss)] // pixels of a window
    fn at_the_sliders_default_the_view_is_ninety_degrees_across_as_it_was_before_the_slider() {
        for window in WINDOWS {
            for (w, h) in views(window) {
                // What the view was given while the slider did nothing here.
                let aspect = w as f32 / h as f32;
                let before = 2.0 * atanf(1.0 / aspect) * (aspect - 0.1) / DEG_TO_RAD;
                let now = classic_field_of_view(window, (w, h), 90.0).unwrap();
                assert_eq!(now.to_bits(), before.to_bits(), "{w}x{h}");
                let across = drawn(window, (w, h), 90.0).1;
                assert!((across - 90.0).abs() < 0.01, "{w}x{h}: {across}");
            }
        }
        assert_eq!(classic_field_of_view((800, 600), (0, 10), 90.0), None);
        assert_eq!(classic_field_of_view((800, 600), (10, 0), 90.0), None);
    }

    /// Behaviour: options.client-page.the-classic-view-follows-the-field-of-view
    #[test]
    fn the_angle_up_and_down_follows_the_slider_in_proportion_up_to_its_limit() {
        for window in WINDOWS {
            for view in views(window) {
                let usual = drawn(window, view, 90.0).0;
                let limit = TALLEST_VIEW_DEGREES.max(usual);
                for setting in [10.0, 45.0, 89.5, 90.0, 120.0, 160.0] {
                    let (up, across) = drawn(window, view, setting);
                    let wanted = (usual * setting / 90.0).min(limit);
                    assert!((up - wanted).abs() < 0.01, "{view:?} at {setting}: {up}");
                    assert!(across > 0.0 && across < 180.0, "{view:?} at {setting}");
                }
            }
        }
    }

    /// Behaviour: rendering.ultrawide.a-wider-window-is-as-tall-as-the-usual-one-and-shows-more-to-the-sides
    #[test]
    fn an_ultrawide_window_is_as_tall_as_a_16_9_one_wherever_the_slider_is() {
        let mut unlimited = 0;
        for (window, normal) in [
            ((3440, 1440), (2560, 1440)),
            ((5120, 1440), (2560, 1440)),
            ((3840, 1080), (1920, 1080)),
        ] {
            for (view, usual) in views(window).into_iter().zip(views(normal)) {
                for setting in [10.0, 45.0, 90.0, 120.0, 160.0] {
                    let (up, across) = drawn(window, view, setting);
                    let (normal_up, normal_across) = drawn(normal, usual, setting);
                    let at = format!("{window:?} {view:?} at {setting}: {up} {across}");
                    if (across - WIDEST_ULTRAWIDE_DEGREES).abs() < 0.01 {
                        assert!(up < normal_up, "{at}");
                    } else {
                        assert!((up - normal_up).abs() < 0.01, "{at}, not {normal_up}");
                        assert!(across > normal_across, "{at}");
                        unlimited += 1;
                    }
                }
            }
        }
        assert!(unlimited > 30, "{unlimited}");
    }
}

/// Whether a left release while a targeting cursor is armed ends it once the panel under it has
/// acted: only over a panel (a click in the world ends it in the world's own handler).
fn leaves_target(armed: bool, over_panel: bool) -> bool {
    armed && over_panel
}

/// Whether a left press is the second of a double click: within four pixels of the previous press
/// and half a second after it.
fn world_double_click(
    previous: Option<(i32, i32, dereth_primitives::LocalTime)>,
    x: i32,
    y: i32,
    now: dereth_primitives::LocalTime,
) -> bool {
    previous.is_some_and(|(px, py, t)| {
        (x - px).abs() + (y - py).abs() < 4 && crate::clock::milliseconds(now, t) < 500
    })
}

/// A message as the chat window holds it: one trailing line break ends the last line rather than
/// starting an empty one (an empty line inside the message stays).
fn chat_text(text: &str) -> String {
    let line = dereth_client_contract::chat::interface::add_text_to_scroll_trim(text);
    // The game's lines name a speaker as a tag run (`<Tell:IIDString:id:name>name<\Tell>`), which
    // a chat window shows as the name: the markup is read as the retail chat window reads it.
    if line.contains('<') {
        dereth_text::tag::parse(line).text
    } else {
        line.to_owned()
    }
}

/// Stands for any classic window under the pointer: not the 3D view.
const CLASSIC_WINDOW: dereth_client_contract::ElementId = dereth_client_contract::ElementId(0);

/// The right-button release as the game's mouse handling sees it. A release over a window is
/// not a click in the world, so it starts no examine search there: a search started outside the
/// 3D view finds nothing and ends nothing, and would hold off every later single click in the
/// world. A release that ends steering is not one either: the press steered and examines nothing.
fn right_release(
    x: i32,
    y: i32,
    over_window: bool,
) -> dereth_client_runtime::interaction::UiMouseEvent {
    dereth_client_runtime::interaction::UiMouseEvent {
        action: 8,
        start: false,
        x,
        y,
        over: over_window.then_some(CLASSIC_WINDOW),
    }
}

#[cfg(test)]
mod click_and_chat_tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;
    #[test]
    fn a_right_release_over_a_window_is_marked_as_over_one() {
        // A right click on a pack item in the side panel reaches the world's click handler as a
        // release over a window, which ends no search the next world click needs; one in the 3D
        // view is a plain release.
        let over = right_release(650, 300, true);
        assert_eq!((over.action, over.start), (8, false));
        assert_eq!(over.over, Some(CLASSIC_WINDOW));
        assert_eq!(right_release(250, 200, false).over, None);
    }
    #[test]
    fn a_character_is_welcomed_once_on_entering_the_world() {
        let mut due = true;
        let mut chat = vec![];
        deliver_welcome(&mut due, &mut chat);
        deliver_welcome(&mut due, &mut chat);
        assert_eq!(chat, vec![(0, "Welcome to Asheron's Call".to_owned())]);
    }
    #[test]
    fn a_trailing_line_break_adds_no_empty_chat_line() {
        assert_eq!(
            chat_text("You hit the drudge for 5 points of damage!\n"),
            "You hit the drudge for 5 points of damage!"
        );
        assert_eq!(chat_text("a\n\nb"), "a\n\nb");
        assert_eq!(chat_text("plain"), "plain");
    }
    #[test]
    fn a_tell_names_its_sender_without_the_name_markup() {
        assert_eq!(
            chat_text(
                "<Tell:IIDString:1342177281:+Infiltrater>+Infiltrater<\\Tell> tells you, \"yo\"\n"
            ),
            "+Infiltrater tells you, \"yo\""
        );
        assert_eq!(
            chat_text("[General] <Tell:IIDString:0:Bob>Bob<\\Tell> says, \"a < b\""),
            "[General] Bob says, \"a < b\""
        );
        assert_eq!(chat_text("2 < 3 and 4 > 1"), "2 < 3 and 4 > 1");
    }
    #[test]
    fn only_a_left_release_over_a_panel_ends_targeting_after_the_panel_acts() {
        assert!(leaves_target(true, true));
        assert!(!leaves_target(true, false));
        assert!(!leaves_target(false, true));
    }
    #[test]
    fn a_second_press_close_by_and_soon_is_a_double_click() {
        let then = dereth_primitives::LocalTime(10.0);
        let near = dereth_primitives::LocalTime(10.4999);
        assert!(world_double_click(Some((100, 100, then)), 101, 102, near));
        assert!(!world_double_click(Some((100, 100, then)), 110, 100, near));
        assert!(!world_double_click(None, 100, 100, near));
        assert!(!world_double_click(
            Some((100, 100, then)),
            100,
            100,
            dereth_primitives::LocalTime(10.5)
        ));
        assert!(world_double_click(
            Some((100, 100, then)),
            100,
            100,
            dereth_primitives::LocalTime(9.0)
        ));
    }
}

fn open_house_profile(desktop: &mut Desktop, seen: &mut u64, context: &Context<'_>) {
    let notices = context.game.slumlord_notices();
    let visible = context.game.payment_lists().visible && context.game.slumlord().is_some();
    if visible && (notices != *seen || !desktop.is_open("maintenance")) {
        desktop.open("maintenance", context);
    } else if !visible && desktop.is_open("maintenance") {
        desktop.remove_visual("maintenance", context);
    }
    *seen = notices;
}

#[cfg(test)]
mod house_profile_tests {
    use super::*;
    use dereth_client_net::client_session::SessionEvent;
    use dereth_client_runtime::{hud::Hud, objects::ObjectStream};
    use dereth_protocol::{trade::HouseProfileMessage, Message};

    fn with_context(hud: &Hud, objects: &ObjectStream, run: impl FnOnce(&Context<'_>)) {
        run(&Context {
            resources: &crate::resources::Resources::default(),
            layout: crate::panels::Layout::default(),
            now: dereth_primitives::LocalTime(0.0),
            game: &hud.view(objects),
            pregame: &Default::default(),
            keyboard: &Default::default(),
            settings: &Default::default(),
            map_teleport_allowed: false,
            classic: &Default::default(),
        });
    }

    /// Behaviour: panels.house-purchase.each-profile-opens-the-payment-window-once
    #[test]
    fn a_house_profile_opens_once_and_a_repeated_use_reopens_after_close() {
        let mut hud = Hud::new();
        let mut objects = ObjectStream::new();
        let mut desktop = Desktop::new(|id, _, _| crate::panels::services::make(id), (800, 600));
        let mut seen = 0;
        with_context(&hud, &objects, |context| {
            open_house_profile(&mut desktop, &mut seen, context);
            assert!(!desktop.is_open("maintenance"));
        });
        let message = HouseProfileMessage {
            covenant_crystal: ObjectId(9),
            profile: dereth_protocol::trade::HouseProfile {
                house_type: 1,
                ..Default::default()
            },
        };
        let mut blob = HouseProfileMessage::OPCODE.0.to_le_bytes().to_vec();
        blob.extend(dereth_protocol::write_body(&message).unwrap());
        let event = SessionEvent::UiEvent {
            opcode: HouseProfileMessage::OPCODE,
            blob,
        };
        for receipt in 1..=2 {
            objects.world.recv_house_profile(&message);
            hud.apply_events(std::slice::from_ref(&event), &mut objects.world);
            with_context(&hud, &objects, |context| {
                assert_eq!(context.game.slumlord_notices(), receipt);
                open_house_profile(&mut desktop, &mut seen, context);
                assert!(desktop.is_open("maintenance"));
                let mut rebuilt =
                    Desktop::new(|id, _, _| crate::panels::services::make(id), (800, 600));
                open_house_profile(&mut rebuilt, &mut seen, context);
                assert!(
                    rebuilt.is_open("maintenance"),
                    "a rebuilt interface projects the already open session"
                );
                desktop.close("maintenance", context);
            });
            let requests = std::mem::take(&mut desktop.requests);
            assert_eq!(
                requests,
                vec![
                    UiRequest::PaymentList(
                        dereth_client_contract::panels::slumlord::PaymentAction::Close,
                    ),
                    UiRequest::UnregisterSlumlordRange,
                ],
            );
            for request in requests {
                match request {
                    UiRequest::PaymentList(action) => {
                        assert!(objects.world.payment_action(action, |_| None).is_empty());
                    }
                    UiRequest::UnregisterSlumlordRange => {
                        objects.world.unregister_slumlord_range_checks();
                    }
                    _ => unreachable!(),
                }
            }
            assert!(!objects.world.payment_lists_view().visible);
            with_context(&hud, &objects, |context| {
                for _ in 0..3 {
                    open_house_profile(&mut desktop, &mut seen, context);
                    assert!(
                        !desktop.is_open("maintenance"),
                        "an explicit close survives idle projection"
                    );
                }
            });
        }
    }
}

/// An object's face, from its own qualities (the player's) or, for anyone else, from its
/// appraisal, which carries the face textures and palettes (a player of another world's, from what
/// its world shares).
pub(crate) fn portrait_of(
    own: Option<&std::collections::BTreeMap<u32, dereth_primitives::DataId>>,
    appraised: Option<&dereth_protocol::types::AppraisalProfile>,
) -> Option<ClassicPortrait> {
    portrait_from(|k| {
        own.and_then(|d| d.get(&k).map(|v| v.0)).or_else(|| {
            appraised.and_then(|p| dereth_client_model::appraisal_model::inq::data_id(p, k))
        })
    })
}

/// A face from the face data ids: the eyes, nose and mouth textures (9, 10, 11) and the eyes,
/// hair and skin palettes (16, 15, 17). A face needs all six.
fn portrait_from(did: impl Fn(u32) -> Option<u32>) -> Option<ClassicPortrait> {
    let textures = [9, 10, 11].map(|k| did(k).unwrap_or(0));
    let palettes = [16, 15, 17].map(|k| did(k).unwrap_or(0));
    textures
        .iter()
        .chain(&palettes)
        .all(|&v| v != 0)
        .then_some(ClassicPortrait { textures, palettes })
}

#[cfg(test)]
mod portrait_tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;
    #[test]
    fn a_face_needs_all_six_face_data_ids() {
        let all = |k: u32| Some(0x0500_0000 + k);
        let p = portrait_from(all).unwrap();
        assert_eq!(p.textures, [0x0500_0009, 0x0500_000a, 0x0500_000b]);
        assert_eq!(p.palettes, [0x0500_0010, 0x0500_000f, 0x0500_0011]);
        assert!(portrait_from(|k| (k != 15).then_some(1)).is_none());
    }
}

/// The spell a spell-learned message added this frame: one in the book now that was not before.
/// Nothing on the first look at the book (the character's whole book arriving at log-in).
fn learned_spell(
    before: Option<&std::collections::BTreeSet<u32>>,
    now: &std::collections::BTreeSet<u32>,
    message: bool,
) -> Option<u32> {
    let before = before?;
    message
        .then(|| now.difference(before).next().copied())
        .flatten()
}

#[cfg(test)]
mod learned_spell_tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;
    #[test]
    fn a_spell_learned_message_names_the_spell_new_to_the_book() {
        let book = |ids: &[u32]| {
            ids.iter()
                .copied()
                .collect::<std::collections::BTreeSet<u32>>()
        };
        assert_eq!(
            learned_spell(Some(&book(&[1, 2])), &book(&[1, 2, 157]), true),
            Some(157)
        );
        // The log-in book, and a book that changed with no such message, open nothing.
        assert_eq!(learned_spell(None, &book(&[1, 2]), true), None);
        assert_eq!(
            learned_spell(Some(&book(&[1])), &book(&[1, 2]), false),
            None
        );
        assert_eq!(
            learned_spell(Some(&book(&[1, 2])), &book(&[1, 2]), true),
            None
        );
    }
}

/// What Escape does next in the world.
#[derive(Debug, PartialEq)]
enum EscapeStep {
    EndTargeting,
    ClearSelection,
    ClosePages,
}
fn escape_step(armed: bool, selected: bool) -> EscapeStep {
    if armed {
        EscapeStep::EndTargeting
    } else if selected {
        EscapeStep::ClearSelection
    } else {
        EscapeStep::ClosePages
    }
}
#[cfg(test)]
mod escape_tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;
    #[test]
    fn escape_ends_targeting_then_clears_the_selection_then_closes_pages() {
        assert_eq!(escape_step(true, true), EscapeStep::EndTargeting);
        assert_eq!(escape_step(false, true), EscapeStep::ClearSelection);
        assert_eq!(escape_step(false, false), EscapeStep::ClosePages);
    }
}

/// How far the pointer moves from a press on the world before the pressed object is picked up.
const WORLD_DRAG_DISTANCE: i32 = 5;

fn take_preview_drag(
    held: &mut Option<(u64, Preview, i32, i32)>,
    input: &Input,
) -> Option<(u64, Preview, i32, i32)> {
    let Input::PointerMove { x, y } = input else {
        return None;
    };
    let (_, _, px, py) = held.as_ref()?;
    ((x - px).abs().max((y - py).abs()) >= WORLD_DRAG_DISTANCE)
        .then(|| held.take())
        .flatten()
}

#[cfg(test)]
mod paper_doll_drag_tests {
    use super::*;
    /// Behaviour: classic.paper-doll.drag-picks-equipped-item
    #[test]
    fn drag_threshold_keeps_the_original_pick_and_consumes_it_once() {
        let preview = Preview {
            kind: PreviewKind::PaperDoll,
            rect: rect(10, 20, 80, 180),
            object: None,
            appearance: None,
        };
        let mut held = Some((42, preview, 35, 70));
        assert!(take_preview_drag(&mut held, &Input::PointerMove { x: 36, y: 71 }).is_none());
        assert!(held.is_some());
        let (origin, preview, x, y) =
            take_preview_drag(&mut held, &Input::PointerMove { x: 400, y: 500 }).unwrap();
        assert_eq!((origin, x, y), (42, 35, 70));
        assert_eq!(preview.rect, rect(10, 20, 80, 180));
        assert!(held.is_none());
        assert!(take_preview_drag(&mut held, &Input::PointerMove { x: 500, y: 600 }).is_none());
    }
}

/// What a press on the world and a move pick up: the object under the pointer (not the selection:
/// a drag over open ground picks up nothing), at peace, when it lies loose in the world and nobody
/// wields it. Anything fixed in place, such as a lifestone, and any creature stay where they are;
/// the player may pick up only themselves of the creatures, by dragging from their own body.
fn world_drag_object(
    world: &dereth_client_model::World,
    pressed: dereth_primitives::ObjectId,
) -> Option<dereth_primitives::ObjectId> {
    if pressed.0 == 0 {
        return None;
    }
    let w = world.weenie(pressed)?;
    world_drag_allowed(WorldDragFacts {
        at_peace: world.combat.combat_mode.raw() == 1,
        loose: w.current_state != dereth_client_model::weenie::PositionState::InContainer
            && !world.is_owned_by_player(pressed)
            && w.pwd.wielder_id.is_none_or(|id| id.0 == 0),
        fixed: w.pwd.bitfield & 0x4 != 0,
        creature: w.pwd.obj_type & 0x10 != 0,
        player: world.player == Some(pressed),
    })
    .then_some(pressed)
}

#[derive(Clone, Copy, Debug, Default)]
struct WorldDragFacts {
    at_peace: bool,
    loose: bool,
    fixed: bool,
    creature: bool,
    player: bool,
}
fn world_drag_allowed(f: WorldDragFacts) -> bool {
    f.at_peace && (f.player || (f.loose && !f.fixed && !f.creature))
}

#[cfg(test)]
mod world_drag_tests {
    //! Behaviour: none (classic front-end adapter; no retail behaviour claim).
    use super::*;
    #[test]
    fn a_drag_where_no_object_lies_picks_up_nothing_whatever_is_selected() {
        let mut world = dereth_client_model::World::default();
        world.player = Some(dereth_primitives::ObjectId(0x5000_0001));
        world.selected = world.player;
        assert_eq!(
            world_drag_object(&world, dereth_primitives::ObjectId(0)),
            None
        );
    }
    #[test]
    fn only_loose_items_at_peace_can_be_dragged_out_of_the_world() {
        let item = WorldDragFacts {
            at_peace: true,
            loose: true,
            ..Default::default()
        };
        assert!(world_drag_allowed(item));
        assert!(!world_drag_allowed(WorldDragFacts {
            at_peace: false,
            ..item
        }));
        // A lifestone is fixed in place; an NPC is a creature.
        assert!(!world_drag_allowed(WorldDragFacts {
            fixed: true,
            ..item
        }));
        assert!(!world_drag_allowed(WorldDragFacts {
            creature: true,
            ..item
        }));
        assert!(!world_drag_allowed(WorldDragFacts {
            loose: false,
            ..item
        }));
        // The player is the one creature that can be picked up, to drop on the shortcut bar.
        let me = WorldDragFacts {
            at_peace: true,
            creature: true,
            player: true,
            ..Default::default()
        };
        assert!(world_drag_allowed(me));
    }
}

/// The selected object when it lies in the world: not the player, nothing the player owns, and
/// nothing inside a container.
fn world_object(world: &dereth_client_model::World) -> Option<dereth_primitives::ObjectId> {
    world.selected.filter(|&id| {
        world.weenie(id).is_some_and(|w| {
            world.player != Some(id)
                && !world.is_owned_by_player(id)
                && w.current_state != dereth_client_model::weenie::PositionState::InContainer
        })
    })
}

/// The named character options whose bit differs between the option words `old` and `new`, each
/// with its new value, in the options' own order.
fn changed_options(
    old: [u32; 2],
    new: [u32; 2],
) -> Vec<(dereth_client_contract::PlayerOption, bool)> {
    use dereth_client_model::player::options::{OptionWord, PLAYER_OPTIONS};
    dereth_client_contract::PlayerOption::ALL
        .into_iter()
        .filter_map(|option| {
            let (_, word, mask) =
                PLAYER_OPTIONS[dereth_client_runtime::hud::option_ordinal(option)];
            let i = usize::from(word == OptionWord::Two);
            let on = new[i] & mask != 0;
            ((old[i] & mask != 0) != on).then_some((option, on))
        })
        .collect()
}

#[cfg(test)]
mod overlay_stack_tests {
    //! Behaviour: none (where what is drawn from elsewhere stands among this interface's items).
    use super::stack_overlay;
    use dereth_client_contract::overlay::{OverlayItem, PreviewSpace};

    /// An item told apart by `n`.
    fn item(n: u32) -> OverlayItem {
        OverlayItem::Preview {
            space: PreviewSpace::Portal,
            rect: dereth_primitives::Viewport {
                x: n,
                y: 0,
                width: 1,
                height: 1,
            },
        }
    }

    fn names(items: &[OverlayItem]) -> Vec<u32> {
        items
            .iter()
            .map(|i| match i {
                OverlayItem::Preview { rect, .. } => rect.x,
                _ => u32::MAX,
            })
            .collect()
    }

    /// What is drawn from elsewhere stands under the interface, over its windows and under its
    /// modal box, or over everything of it but its pointer.
    #[test]
    fn the_clients_question_stands_over_everything_of_the_interface_but_its_pointer() {
        let items: Vec<OverlayItem> = (0..5).map(item).collect();
        let all = stack_overlay(
            &items,
            Some(2),
            Some(4),
            &[item(10)],
            &[item(20)],
            &[item(30)],
        );
        assert_eq!(names(&all), [10, 0, 1, 20, 2, 3, 30, 4]);
        // No modal box and no pointer drawn: both marks at the end.
        let all = stack_overlay(&items, None, None, &[], &[item(20)], &[item(30)]);
        assert_eq!(names(&all), [0, 1, 2, 3, 4, 20, 30]);
    }
}

#[cfg(test)]
mod option_change_tests {
    //! Behaviour: none (which options a whole-word change names; the wire is tested where the
    //! option change is sent).
    use super::changed_options;
    use dereth_client_contract::PlayerOption as P;

    #[test]
    fn a_word_change_names_each_option_it_moves_and_no_other() {
        // Allegiance chat (first word bit 30) on, General chat (second word bit 8) off, and the
        // unnamed first bit (automatic shortcuts) moved too.
        let old = [0, 0x100];
        let new = [0x4000_0001, 0];
        assert_eq!(
            changed_options(old, new),
            vec![(P::HearAllegianceChat, true), (P::HearGeneralChat, false)]
        );
        assert!(changed_options(new, new).is_empty());
    }
}

/// Whether a chat window with message filter `filter` shows a line of chat type `ty`: the
/// filter has one bit per type.
#[cfg(test)]
fn shows(filter: u64, ty: u32) -> bool {
    dereth_client_contract::chat::interface::type_is_active(filter, ty)
}

#[cfg(test)]
mod chat_filter_tests {
    //! Behaviour: none (the filter's bit per chat type; the page that sets it is tested where
    //! it is drawn).
    use super::shows;

    #[test]
    fn a_filter_shows_the_types_whose_bits_it_has() {
        let all_but_status_line =
            dereth_client_contract::options::sheet::MAIN_WINDOW_DEFAULT_FILTER;
        assert!(shows(all_but_status_line, 0));
        assert!(!shows(all_but_status_line, 26));
        // The General channel's group off: its type no longer reaches the window.
        let general = 0x0800_0000;
        assert!(shows(all_but_status_line, 27));
        assert!(!shows(all_but_status_line & !general, 27));
    }
}

#[cfg(test)]
#[path = "../tests/chat_adapter.rs"]
mod chat_tests;

#[cfg(test)]
#[path = "../tests/spell_adapter.rs"]
mod spell_tests;
