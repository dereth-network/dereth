//! Host capabilities: what a host can do. A plugin lists the ones it needs and checks the optional
//! ones at run time.

use std::fmt;

use crate::version::ApiVersion;

/// One host capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostCapability {
    /// Reads, events, chat, actions, the store and tasks. Every host has it.
    Core,
    /// Declared windows.
    UiWindow,
    /// Always-on-screen declared HUDs.
    UiHud,
    /// Icons from the game's data by id.
    UiIcons,
    /// Markers and labels on objects or positions in the world.
    OverlayWorld,
    /// A direction arrow toward a target.
    OverlayArrow,
    /// Extra radar blips.
    OverlayRadar,
    /// Points and lines on the world or dungeon map.
    OverlayMap,
    /// Where the player presses the game's world map, heard as `map.clicked`.
    MapClicks,
    /// The objects the player picks in the world for the plugins, heard as `world.picked`.
    WorldPicks,
    /// The game's camera, worked by a plugin as its own keys work it (`ui.camera`).
    UiCamera,
    /// A floor under the light the world is drawn with, and the light it is drawn with.
    WorldLight,
    /// Sounds a plugin plays: the game's own, or files of its package.
    AudioPlay,
    /// The client's own move-to machine.
    NavMoveto,
    /// The client can sit for a rest and stand again.
    NavSit,
    /// Journeys planned and carried out by the client: walking, portals and recalls.
    NavJourney,
    /// The client's walking routes and lines of sight, answered without moving.
    NavPath,
    /// The character list, and logging in and out.
    SessionPregame,
    /// A notice on the character screen, with a log-out.
    SessionNotice,
    /// The bus between the clients on one machine.
    PeersLocal,
    /// The plugin's own HTTPS fetches.
    NetHttp,
    /// The read-only decoded message stream.
    Messages,
    /// Moving and hiding the retail interface's panels.
    RetailUi,
    /// The game's own data, read only: landblocks and dungeon cells.
    GameData,
    /// What the character's items make used on one another, where the world answers.
    CraftRecipes,
    /// Windows of the plugin's own drawing: its triangles drawn over the game.
    UiImmediate,
    /// Typed and pasted text for those windows, and copying to the clipboard.
    UiImmediateText,
    /// Game objects dragged between the host's windows and the plugin's windows of its own drawing.
    UiDrag,
    /// The character's contracts as the game's quest tracker keeps them, and abandoning one.
    Quests,
    /// The character's quest flags as the server lists them, where it does.
    QuestsFlags,
    /// The game's shortcut bar: what each slot holds, heard as `toolbar.changed`, and using a slot.
    Toolbar,
    /// The player's keys for the game's actions and the plugin's commands: read, and, after the
    /// player's gesture, a key captured in the host's prompt and given to one.
    Bindings,
    /// The status board between the plugins in one client: short values each publishes for the
    /// others, read or heard as `status.changed`.
    Status,
}

impl HostCapability {
    pub const ALL: [Self; 33] = [
        Self::Core,
        Self::UiWindow,
        Self::UiHud,
        Self::UiIcons,
        Self::OverlayWorld,
        Self::OverlayArrow,
        Self::OverlayRadar,
        Self::OverlayMap,
        Self::MapClicks,
        Self::WorldPicks,
        Self::UiCamera,
        Self::WorldLight,
        Self::AudioPlay,
        Self::NavMoveto,
        Self::NavSit,
        Self::NavJourney,
        Self::NavPath,
        Self::SessionPregame,
        Self::SessionNotice,
        Self::PeersLocal,
        Self::NetHttp,
        Self::Messages,
        Self::RetailUi,
        Self::GameData,
        Self::CraftRecipes,
        Self::UiImmediate,
        Self::UiImmediateText,
        Self::UiDrag,
        Self::Quests,
        Self::QuestsFlags,
        Self::Toolbar,
        Self::Bindings,
        Self::Status,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::UiWindow => "ui.window",
            Self::UiHud => "ui.hud",
            Self::UiIcons => "ui.icons",
            Self::OverlayWorld => "overlay.world",
            Self::OverlayArrow => "overlay.arrow",
            Self::OverlayRadar => "overlay.radar",
            Self::OverlayMap => "overlay.map",
            Self::MapClicks => "map.clicks",
            Self::WorldPicks => "world.picks",
            Self::UiCamera => "ui.camera",
            Self::WorldLight => "world.light",
            Self::AudioPlay => "audio.play",
            Self::NavMoveto => "nav.moveto",
            Self::NavSit => "nav.sit",
            Self::NavJourney => "nav.journey",
            Self::NavPath => "nav.path",
            Self::SessionPregame => "session.pregame",
            Self::SessionNotice => "session.notice",
            Self::PeersLocal => "peers.local",
            Self::NetHttp => "net.http",
            Self::Messages => "messages",
            Self::RetailUi => "retail_ui",
            Self::GameData => "game.data",
            Self::CraftRecipes => "craft.recipes",
            Self::UiImmediate => "ui.immediate",
            Self::UiImmediateText => "ui.immediate.textinput",
            Self::UiDrag => "ui.drag",
            Self::Quests => "quests",
            Self::QuestsFlags => "quests.flags",
            Self::Toolbar => "toolbar",
            Self::Bindings => "bindings",
            Self::Status => "status",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == s)
    }

    /// The contract version that added it ([`ApiVersion::FIRST_RELEASED`] for one the first
    /// released host had, whenever it came).
    #[must_use]
    pub const fn since(self) -> ApiVersion {
        match self {
            Self::UiImmediate | Self::UiImmediateText => ApiVersion::new(0, 8),
            Self::AudioPlay => ApiVersion::new(0, 11),
            Self::Status => ApiVersion::new(0, 16),
            Self::NavSit => ApiVersion::new(0, 17),
            Self::SessionNotice => ApiVersion::new(0, 18),
            Self::WorldPicks
            | Self::UiCamera
            | Self::WorldLight
            | Self::UiDrag
            | Self::Quests
            | Self::QuestsFlags
            | Self::Toolbar
            | Self::Bindings => ApiVersion::new(0, 10),
            Self::Core
            | Self::UiWindow
            | Self::UiHud
            | Self::UiIcons
            | Self::OverlayWorld
            | Self::OverlayArrow
            | Self::OverlayRadar
            | Self::OverlayMap
            | Self::MapClicks
            | Self::NavMoveto
            | Self::NavJourney
            | Self::NavPath
            | Self::SessionPregame
            | Self::PeersLocal
            | Self::NetHttp
            | Self::Messages
            | Self::RetailUi
            | Self::GameData
            | Self::CraftRecipes => ApiVersion::FIRST_RELEASED,
        }
    }

    /// Whether it needs the game drawn: the world, its camera, its radar or map, the game's own
    /// interface or its pictures. A host that draws nothing (a headless or a terminal client)
    /// offers none of these, and can offer every other capability, `core` among them.
    #[must_use]
    pub const fn needs_drawing(self) -> bool {
        matches!(
            self,
            Self::UiIcons
                | Self::OverlayWorld
                | Self::OverlayArrow
                | Self::OverlayRadar
                | Self::OverlayMap
                | Self::MapClicks
                | Self::WorldPicks
                | Self::UiCamera
                | Self::WorldLight
                | Self::RetailUi
                | Self::UiDrag
        )
    }

    /// The events it brings: a host that offers it lets a plugin hear each one. A capability that
    /// brings none here brings operations or drawing instead.
    #[must_use]
    pub const fn events(self) -> &'static [&'static str] {
        match self {
            Self::UiWindow => &["ui.clicked", "ui.closed"],
            Self::MapClicks => &["map.clicked"],
            Self::WorldPicks => &["world.picked"],
            Self::NavMoveto => &["nav.point_reached"],
            Self::NavJourney => &[
                "nav.journey_planned",
                "nav.journey_leg",
                "nav.journey_learned",
            ],
            Self::SessionPregame => &["session.pregame", "session.login", "session.login_failed"],
            Self::PeersLocal => &["peers.message"],
            Self::Messages => &["messages.any"],
            Self::UiImmediate => &["ui.immediate.screen", "ui.immediate.input"],
            Self::UiDrag => &["ui.dropped", "ui.drag_ended"],
            Self::Quests => &["quests.changed"],
            Self::QuestsFlags => &["quests.flags_changed"],
            Self::Toolbar => &["toolbar.changed"],
            Self::Status => &["status.changed"],
            _ => &[],
        }
    }

    /// What it is, in a sentence, for the generated reference.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Core => "Reads, events, chat, actions, the store and tasks. Every host has it.",
            Self::UiWindow => "Declared windows.",
            Self::UiHud => "Always-on-screen declared HUDs.",
            Self::UiIcons => "Icons from the game's data by id.",
            Self::OverlayWorld => "Markers and labels on objects or positions in the world.",
            Self::OverlayArrow => "A direction arrow toward a target.",
            Self::OverlayRadar => "Extra radar blips.",
            Self::OverlayMap => "Points and lines on the world or dungeon map.",
            Self::MapClicks => {
                "Where the player presses the game's world map, heard as `map.clicked`."
            }
            Self::WorldPicks => {
                "The objects the player picks in the world for the plugins, with a key of their own, heard as `world.picked`."
            }
            Self::UiCamera => {
                "The game's camera, turned, raised, lowered and zoomed by a plugin as its own keys do it (`ui.camera`)."
            }
            Self::WorldLight => {
                "A floor under the ambient light the world is drawn with (`world.light_floor`), and \
                 the ambient light it is drawn with now, with and without the floor (`world.light`)."
            }
            Self::AudioPlay => {
                "Sounds a plugin plays once (`audio.play`): one of the game's own by its id, or a \
                 WAV file of its package, at a volume, under the player's own sound settings."
            }
            Self::NavMoveto => "The client's own move-to machine.",
            Self::NavSit => "Sit for a rest (`nav.sit`) and stand again on stopping or interruption.",
            Self::NavJourney => {
                "Journeys the client plans and carries out: walking round what is in the way, \
                 portals and the character's recalls."
            }
            Self::NavPath => {
                "The client's walking route to a place or an object, round walls and through doors, \
                 from elsewhere or to near it; and its questions of the world: lines of sight, \
                 rays, straight walks, places to stand, what ground a place is on, missile arcs \
                 and rooms: answered without moving."
            }
            Self::SessionPregame => "The character list, and logging in and out.",
            Self::SessionNotice => {
                "A short notice with a log-out (`session.logout{ notice = … }`), shown on the \
                 character screen after the plugin's name."
            }
            Self::PeersLocal => "The bus between the clients on one machine.",
            Self::NetHttp => "The plugin's own HTTPS fetches.",
            Self::Messages => "The read-only decoded message stream.",
            Self::RetailUi => "Moving and hiding the retail interface's panels, and opening and closing its pages.",
            Self::GameData => "The game's own data, read only: landblocks and dungeon cells.",
            Self::CraftRecipes => {
                "What the character's items make used on one another, with the chance of each, \
                 where the world answers."
            }
            Self::UiImmediate => {
                "Windows of the plugin's own drawing: the triangles it sends each frame, over \
                 textures it uploads, drawn over the game."
            }
            Self::UiImmediateText => {
                "Typed and pasted text for the plugin's windows of its own drawing, and copying \
                 text to the clipboard while one of them has the focus."
            }
            Self::UiDrag => {
                "Game objects dragged between the host's windows and the plugin's windows of its \
                 own drawing: what the player carries, a drop on the plugin's window, and a drag \
                 the plugin starts."
            }
            Self::Quests => {
                "The character's quests as the game's quest tracker keeps them: each contract it \
                 holds, its stage and timers, as the server sends them, with the game's own text \
                 for it; and abandoning one."
            }
            Self::QuestsFlags => {
                "The character's quest flags as the server lists them when asked (its `@myquests` \
                 answer): each flag's solves, when it was last solved and when it can be solved \
                 again; or that the server does not share them."
            }
            Self::Toolbar => {
                "The game's shortcut bar: what each of its slots holds, heard as `toolbar.changed` \
                 when that changes, and using what a slot holds (`character.use_shortcut`)."
            }
            Self::Bindings => {
                "The player's keys, by what they do: the keys on each of the game's actions and on \
                 the plugin's own commands, as text; and, after the player's gesture, a key the \
                 player presses in the host's own prompt, given to one of them and taken from \
                 whatever had it. A plugin never sees a key, only its name."
            }
            Self::Status => {
                "The status board between the plugins in one client: short values each plugin \
                 publishes under keys of its own, which the others read, or subscribe to and hear \
                 each change of as `status.changed`."
            }
        }
    }
}

/// How far a host backs a capability it offers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Backing {
    /// It does it, and the player sees it where there is something to see.
    #[default]
    Full,
    /// It keeps what a plugin sets, answers reads of it and lets a test drive it, but draws
    /// nothing: a host with no screen, or one whose client cannot show it.
    Kept,
    /// Full, except these parts (node kinds of a declared window, kinds of mark in the world),
    /// which it keeps and does not draw.
    KeptParts(Vec<String>),
}

impl Backing {
    /// As a plugin reads it: `"full"`, `"kept"`, or `{ kept = [parts] }`.
    #[must_use]
    pub fn to_value(&self) -> crate::Value {
        use crate::Value;
        match self {
            Self::Full => Value::from("full"),
            Self::Kept => Value::from("kept"),
            Self::KeptParts(parts) => Value::map().with(
                "kept",
                Value::List(parts.iter().map(|p| Value::from(p.as_str())).collect()),
            ),
        }
    }
}

impl fmt::Display for HostCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::{Backing, HostCapability};
    use crate::Value;

    #[test]
    fn a_backing_reads_as_full_kept_or_its_kept_parts() {
        assert_eq!(Backing::Full.to_value(), Value::from("full"));
        assert_eq!(Backing::Kept.to_value(), Value::from("kept"));
        assert_eq!(
            Backing::KeptParts(vec!["canvas".into()])
                .to_value()
                .to_json(),
            r#"{"kept":["canvas"]}"#
        );
    }

    #[test]
    fn every_event_a_capability_brings_is_one_of_the_interfaces() {
        for c in HostCapability::ALL {
            for e in c.events() {
                assert!(crate::event::is_known(crate::Game::Dereth, e), "{c}: {e}");
            }
        }
    }

    #[test]
    fn core_and_the_declared_windows_need_nothing_drawn_and_the_world_light_does() {
        for c in [
            HostCapability::Core,
            HostCapability::UiWindow,
            HostCapability::UiHud,
            HostCapability::UiImmediate,
            HostCapability::SessionPregame,
            HostCapability::Messages,
        ] {
            assert!(!c.needs_drawing(), "{c}");
        }
        for c in [
            HostCapability::WorldLight,
            HostCapability::UiCamera,
            HostCapability::WorldPicks,
            HostCapability::OverlayWorld,
            HostCapability::UiDrag,
        ] {
            assert!(c.needs_drawing(), "{c}");
        }
    }

    #[test]
    fn every_capability_round_trips_through_its_name() {
        for c in HostCapability::ALL {
            assert_eq!(HostCapability::parse(c.name()), Some(c));
        }
        assert_eq!(HostCapability::parse("ui"), None);
    }
}
