//! Which interface the client shows: the modern interface, the same windows arranged as the fixed
//! panels they were until 2013, the classic one the game had before its 2005 redesign, or Horizon,
//! the client's own.
//!
//! This is this client's own option, not a retail one. [`INTERFACE`] holds a value of
//! [`Interface`]. It is registered in the option value store beside the retail options
//! ([`crate::options::store::init`]) as an unsigned enumeration whose choice labels are literal
//! text, so any front end lists it from [`crate::options::store::choice_rows`] and writes it with
//! [`crate::view::UiRequest::SetPreference`], as it does a retail option. The client switches live.
//! The classic interface draws from the early-2005 portal: without those files it is refused, the
//! current interface stays, and the client says why ([`REQUIRES_CLASSIC_FILES`]). Horizon draws
//! from its own art, which the host hands the client: while the art is still loading the choice
//! waits, the current interface stays and the client says so ([`HORIZON_ART_LOADING`]), and the
//! choice is followed once the art is in; on a host that cannot get it, Horizon is refused as the
//! classic interface is ([`REQUIRES_HORIZON_ART`]).
//!
//! A run the launcher starts on a world is told the world and the launcher's interface, the
//! default for every world. It starts in the one the player last chose in game on that world,
//! else in the default ([`world_start`]), and a switch made in game is kept for that world alone
//! ([`WorldChoice`], under [`WORLD_SECTION`]). A world kept in the classic interface starts in the
//! default when the classic interface's files are not here, and the chat says so
//! ([`classic_missing_notice`]).

use crate::view::PrefValue;

/// `[UI] Interface`: the interface the client shows.
pub const INTERFACE: &str = crate::options::names::INTERFACE;

/// The option's caption, literal text like its choices.
pub const CAPTION: &str = "Interface";

/// What [`INTERFACE`] says when the classic interface cannot be shown for want of its files.
pub const REQUIRES_CLASSIC_FILES: &str = "The classic interface requires classic DATs";

/// What it says when the host cannot draw the classic interface's text.
pub const REQUIRES_FONTS: &str = "The classic interface needs the system's fonts";

/// What it says when the host cannot get the Horizon interface's art.
pub const REQUIRES_HORIZON_ART: &str = "The Horizon interface's art is not available";

/// What it says when Horizon is chosen while its art is still loading.
pub const HORIZON_ART_LOADING: &str =
    "The Horizon interface's art is still loading: it is shown once it has loaded";

/// The interfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Interface {
    /// The modern interface.
    #[default]
    Modern,
    /// The modern interface's windows as fixed panels round the view, as the game had them until
    /// 2013.
    Fixed,
    /// The interface before the 2005 redesign.
    Classic,
    /// Horizon, the client's own interface.
    Horizon,
}

impl Interface {
    /// Every interface, in the order the options list them.
    pub const ALL: [Self; 4] = [Self::Modern, Self::Fixed, Self::Classic, Self::Horizon];

    /// The interface whose windows, options, keys and chat this one has: the fixed panels are the
    /// modern interface's own, in other places. Every other interface is its own.
    #[must_use]
    pub const fn windows_of(self) -> Self {
        match self {
            Self::Fixed => Self::Modern,
            own => own,
        }
    }

    /// The preference value.
    #[must_use]
    pub const fn value(self) -> i32 {
        match self {
            Self::Modern => 0,
            Self::Classic => 1,
            Self::Horizon => 2,
            Self::Fixed => 3,
        }
    }

    /// The interface a preference value names; anything else is the modern one.
    #[must_use]
    pub const fn from_value(v: i32) -> Self {
        match v {
            1 => Self::Classic,
            2 => Self::Horizon,
            3 => Self::Fixed,
            _ => Self::Modern,
        }
    }

    /// Its name, as the options list it and the preferences file holds it: the only place it is
    /// written, so a new name is one change here.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Modern => "Modern",
            Self::Fixed => "Fixed",
            Self::Classic => "Classic",
            Self::Horizon => "Horizon",
        }
    }

    /// The interface a stored preference value names.
    #[must_use]
    pub fn of(v: &PrefValue) -> Self {
        match v {
            PrefValue::Int(i) => Self::from_value(*i),
            _ => Self::Modern,
        }
    }

    /// The interface the store holds now.
    #[must_use]
    pub fn chosen() -> Self {
        super::store::inq_value(INTERFACE).map_or(Self::Modern, |v| Self::of(&v))
    }
}

/// The value a preferences-file string stands for; `None` for another name or a word it cannot
/// read. A plain number is read as the value.
#[must_use]
pub fn parse_value(name: &str, raw: &str) -> Option<i32> {
    if !name.eq_ignore_ascii_case(INTERFACE) {
        return None;
    }
    if let Ok(v) = raw.trim().parse::<i32>() {
        return Some(Interface::from_value(v).value());
    }
    let word = raw.trim();
    Interface::ALL
        .iter()
        .find(|i| i.label().eq_ignore_ascii_case(word))
        .map(|i| i.value())
}

/// How the store's save writes the value; `None` for any other name.
#[must_use]
pub fn convert_to_string(name: &str, v: &PrefValue) -> Option<String> {
    if !name.eq_ignore_ascii_case(INTERFACE) {
        return None;
    }
    Some(Interface::of(v).label().to_string())
}

/// The choices an options list shows; `None` for any other name.
#[must_use]
pub fn choice_rows(name: &str) -> Option<Vec<super::store::Choice>> {
    if !name.eq_ignore_ascii_case(INTERFACE) {
        return None;
    }
    Some(
        Interface::ALL
            .iter()
            .map(|i| super::store::Choice {
                label: i.label().to_string(),
                value: i.value(),
            })
            .collect(),
    )
}

/// Register the option in the option value store, holding the modern interface: what a run built
/// in code (a test, a tool) starts in. A player starts in [`NEW_PLAYER`] ([`start_new_player`]).
pub fn register() -> usize {
    usize::from(super::store::register_preference(
        INTERFACE,
        PrefValue::Int(Interface::Modern.value()),
        super::store::DataType::UInt,
    ))
}

/// The interface a new player starts in, one whose preferences name none: the launcher offers it
/// first, and the browser client starts in it.
pub const NEW_PLAYER: Interface = Interface::Horizon;

/// The interface a new player starts in when the desktop client is started on its own, without
/// the launcher (which asks the player once and writes the answer): the modern interface, the
/// retail client's own.
pub const NEW_PLAYER_ON_ITS_OWN: Interface = Interface::Modern;

/// The interface the preferences file `ini` names, when it names one this client reads; the
/// last such line, as the load takes the last.
#[must_use]
pub fn named_in(ini: &crate::persist::preferences::UserPreferences) -> Option<Interface> {
    ini.entries
        .iter()
        .rev()
        .filter(|(key, _)| key.trim().eq_ignore_ascii_case(INTERFACE))
        .find_map(|(_, raw)| parse_value(INTERFACE, raw))
        .map(Interface::from_value)
}

/// Name `interface` in the preferences file `ini` as the client's own save writes the option: its
/// word under `[UI]`, every other line kept where it is. A file that names the interface on more
/// than one line has each of them say it, so [`named_in`] reads it back whichever line it takes.
/// What another program (the launcher) writes for the client to start in.
pub fn write_in(ini: &mut crate::persist::preferences::UserPreferences, interface: Interface) {
    let word = interface.label();
    let mut named = false;
    for (key, value) in &mut ini.entries {
        if key.trim().eq_ignore_ascii_case(INTERFACE) {
            word.clone_into(value);
            named = true;
        }
    }
    if !named {
        if let Some((section, key)) = INTERFACE.rsplit_once('.') {
            ini.write_profile_string(section, key, word);
        }
    }
}

/// Start a player whose preferences (`ini`; `None` when there is no file) name no interface in
/// `first`, after the file is loaded; a player whose preferences name one keeps it. True when
/// `first` was given.
pub fn start_new_player(
    ini: Option<&crate::persist::preferences::UserPreferences>,
    first: Interface,
) -> bool {
    if ini.and_then(named_in).is_some() {
        return false;
    }
    super::store::set_value(INTERFACE, PrefValue::Int(first.value()))
}

/// The section of the preferences file that keeps, for each world the launcher names, the
/// interface the player last chose in game there: `<world>=<interface>`.
pub const WORLD_SECTION: &str = "WorldInterface";

/// The key a world's interface is kept under: the launcher's name for it, lowercased, with
/// anything but ASCII letters, digits, `-` and `_` made `_`. `None` for an empty name.
#[must_use]
pub fn world_key(world: &str) -> Option<String> {
    let key: String = world
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    (!key.is_empty()).then_some(key)
}

/// The interface the player last chose in game on `world`, as `ini` keeps it.
#[must_use]
pub fn kept_for_world(
    ini: &crate::persist::preferences::UserPreferences,
    world: &str,
) -> Option<Interface> {
    let key = crate::persist::preferences::UserPreferences::key(WORLD_SECTION, &world_key(world)?);
    ini.entries
        .iter()
        .rev()
        .filter(|(k, _)| k.trim().eq_ignore_ascii_case(&key))
        .find_map(|(_, raw)| parse_value(INTERFACE, raw))
        .map(Interface::from_value)
}

/// What the chat says when a world kept in the classic interface starts in `start` because the
/// classic interface's files are not here.
#[must_use]
pub fn classic_missing_notice(start: Interface) -> String {
    format!(
        "Classic needs Classic data files: starting in {}.",
        start.label()
    )
}

/// The interface a run on a world starts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldStart {
    /// The interface to start in; `None` leaves it to the preferences file and the new-player
    /// rule ([`start_new_player`]).
    pub interface: Option<Interface>,
    /// The world is kept in the classic interface, whose files are not here, so the run starts
    /// in the default instead.
    pub classic_missing: bool,
}

/// The interface a run starts in on `world` (the launcher's name for it, `None` when no launcher
/// named one), from the preferences `ini`: the one the player last chose in game there, else
/// `default`, the launcher's choice for every world. A world kept in the classic interface starts
/// in `default` when the classic interface's files are not here (`classic_files`).
#[must_use]
pub fn world_start(
    ini: Option<&crate::persist::preferences::UserPreferences>,
    world: Option<&str>,
    default: Option<Interface>,
    classic_files: bool,
) -> WorldStart {
    let own = world
        .zip(ini)
        .and_then(|(world, ini)| kept_for_world(ini, world));
    match own {
        Some(Interface::Classic) if !classic_files => WorldStart {
            interface: default,
            classic_missing: true,
        },
        Some(own) => WorldStart {
            interface: Some(own),
            classic_missing: false,
        },
        None => WorldStart {
            interface: default,
            classic_missing: false,
        },
    }
}

/// One run's interface on a world the launcher named: the world, the interface the run started
/// in, and the one the player chose in game, once they have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldChoice {
    /// The launcher's name for the world.
    pub world: String,
    /// The interface the run started in.
    pub started: Interface,
    /// The interface the player switched to in game, if they did.
    pub chosen: Option<Interface>,
}

impl WorldChoice {
    /// A run on `world` that started in `started`.
    #[must_use]
    pub fn new(world: &str, started: Interface) -> Self {
        Self {
            world: world.to_owned(),
            started,
            chosen: None,
        }
    }

    /// The interface shown is now `shown`. Until the player switches, the only switch is the one
    /// to the interface the run started in, which is not a choice; any other is.
    pub fn shown(&mut self, shown: Interface) {
        if self.chosen.is_some() || shown != self.started {
            self.chosen = Some(shown);
        }
    }

    /// Keep the player's choice for the world in `ini`, when they made one; a world they did not
    /// change keeps following the default. True when it was kept.
    pub fn keep(&self, ini: &mut crate::persist::preferences::UserPreferences) -> bool {
        let (Some(chosen), Some(key)) = (self.chosen, world_key(&self.world)) else {
            return false;
        };
        ini.write_profile_string(WORLD_SECTION, &key, chosen.label());
        true
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (an option's own values; the switch it drives is tested where it happens).
    use super::*;

    #[test]
    fn the_interface_reads_its_file_words_and_numbers_and_writes_its_word() {
        for word in ["modern", "Modern", " MODERN "] {
            assert_eq!(parse_value("ui.interface", word), Some(0));
        }
        assert_eq!(parse_value("UI.Interface", "classic"), Some(1));
        assert_eq!(parse_value("UI.Interface", "horizon"), Some(2));
        for word in ["Retail", "retail", " RETAIL ", "unknown"] {
            assert_eq!(parse_value("UI.Interface", word), None);
        }
        assert_eq!(parse_value("UI.Interface", "fixed"), Some(3));
        for (word, value) in [
            ("1", 1),
            ("0", 0),
            ("2", 2),
            ("3", 3),
            ("9", 0),
            ("-1", 0),
            ("+1", 1),
        ] {
            assert_eq!(parse_value("UI.Interface", word), Some(value));
        }
        assert_eq!(parse_value("Render.Sky", "classic"), None);
        assert_eq!(
            convert_to_string("UI.Interface", &PrefValue::Int(1)).as_deref(),
            Some("Classic")
        );
        let rows = choice_rows("UI.Interface").expect("interface choices");
        assert_eq!(
            rows.iter()
                .map(|r| (r.label.as_str(), r.value))
                .collect::<Vec<_>>(),
            [("Modern", 0), ("Fixed", 3), ("Classic", 1), ("Horizon", 2)]
        );
    }

    #[test]
    fn stored_modern_round_trips_and_retired_names_leave_the_active_interface_unchanged() {
        use crate::{options::store, persist::preferences::UserPreferences};
        store::init();
        register();
        store::set_value(INTERFACE, PrefValue::Int(1));
        for word in ["Retail", "retail", " RETAIL "] {
            let ini = UserPreferences::parse(&format!("[UI]\nInterface={word}\n")).unwrap();
            assert_eq!(store::load(&ini), (0, 1));
            assert_eq!(store::inq_value(INTERFACE), Some(PrefValue::Int(1)));
        }
        let ini = UserPreferences::parse("[UI]\nInterface=mOdErN\n").unwrap();
        assert_eq!(store::load(&ini), (1, 0));
        assert_eq!(store::inq_value(INTERFACE), Some(PrefValue::Int(0)));
        let saved = store::save().to_text();
        assert!(saved.contains("Interface=Modern"));
        store::set_value(INTERFACE, PrefValue::Int(1));
        let restored = UserPreferences::parse(&saved).unwrap();
        assert_eq!(store::load(&restored).1, 0);
        assert_eq!(store::inq_value(INTERFACE), Some(PrefValue::Int(0)));
    }

    #[test]
    fn a_player_whose_preferences_name_no_interface_starts_in_horizon_and_a_saved_one_is_kept() {
        use crate::{options::store, persist::preferences::UserPreferences};
        let start = |file: Option<&str>| {
            store::init();
            let ini = file.map(|text| UserPreferences::parse(text).unwrap());
            if let Some(ini) = &ini {
                store::load(ini);
            }
            let started = start_new_player(ini.as_ref(), NEW_PLAYER);
            (started, Interface::chosen())
        };
        assert_eq!(NEW_PLAYER, Interface::Horizon);
        assert_eq!(start(None), (true, Interface::Horizon), "no file at all");
        assert_eq!(
            start(Some("[Display]\nFullScreen=True\n")),
            (true, Interface::Horizon),
            "a file with no interface in it, as the original game's"
        );
        assert_eq!(
            start(Some("[UI]\nInterface=Retail\n")),
            (true, Interface::Horizon),
            "a word this client does not read names none"
        );
        for (saved, kept) in [
            ("Modern", Interface::Modern),
            ("classic", Interface::Classic),
            ("Horizon", Interface::Horizon),
            ("0", Interface::Modern),
        ] {
            assert_eq!(
                start(Some(&format!("[UI]\nInterface={saved}\n"))),
                (false, kept),
                "{saved}"
            );
        }
        assert_eq!(
            start(Some("[UI]\nInterface=Classic\nInterface=Modern\n")),
            (false, Interface::Modern),
            "the last line, as the load takes it"
        );
    }

    #[test]
    fn an_interface_written_into_a_file_is_the_one_the_client_starts_in_and_the_rest_is_kept() {
        use crate::{options::store, persist::preferences::UserPreferences};
        let written = |text: &str, choice: Interface| {
            let mut ini = UserPreferences::parse(text).unwrap();
            write_in(&mut ini, choice);
            ini.to_text()
        };
        let starts_in = |text: &str| {
            store::init();
            let ini = UserPreferences::parse(text).unwrap();
            store::load(&ini);
            let started = start_new_player(Some(&ini), NEW_PLAYER);
            (started, Interface::chosen())
        };
        for choice in Interface::ALL {
            let fresh = written("", choice);
            assert_eq!(fresh, format!("[UI]\nInterface={}\n", choice.label()));
            assert_eq!(starts_in(&fresh), (false, choice), "{fresh}");
        }
        // The original game's file: its own lines and line ends kept, the interface added to its
        // own `[UI]` section.
        let original = "[Display]\r\nFullScreen=True\r\n[UI]\r\nChatFontSize=12\r\n[Net]\r\nUserName=keep-me\r\n";
        assert_eq!(
            written(original, Interface::Classic),
            "[Display]\r\nFullScreen=True\r\n[UI]\r\nChatFontSize=12\r\nInterface=Classic\r\n[Net]\r\nUserName=keep-me\r\n"
        );
        assert_eq!(
            starts_in(&written(original, Interface::Modern)),
            (false, Interface::Modern)
        );
        // A word this client does not read, and a second line after it, both take the choice.
        let twice = written(
            "[UI]\nInterface=Retail\nInterface=Bogus\n",
            Interface::Modern,
        );
        assert_eq!(twice, "[UI]\nInterface=Modern\nInterface=Modern\n");
        assert_eq!(starts_in(&twice), (false, Interface::Modern));
    }

    /// A run on `world` that started in what [`world_start`] gave, in which the player switched
    /// to each of `switches`, saved into `ini`.
    fn play(
        ini: &mut crate::persist::preferences::UserPreferences,
        world: &str,
        default: Interface,
        switches: &[Interface],
    ) -> Interface {
        let started = world_start(Some(ini), Some(world), Some(default), true)
            .interface
            .unwrap();
        let mut run = WorldChoice::new(world, started);
        // The client shows the interface it started in first.
        run.shown(started);
        for &to in switches {
            run.shown(to);
        }
        run.keep(ini);
        started
    }

    #[test]
    fn a_world_never_changed_in_game_starts_in_the_default() {
        use crate::persist::preferences::UserPreferences;
        let mut ini = UserPreferences::parse("[UI]\nInterface=Modern\n").unwrap();
        assert_eq!(
            world_start(Some(&ini), Some("eor"), Some(Interface::Horizon), true),
            WorldStart {
                interface: Some(Interface::Horizon),
                classic_missing: false
            },
            "the default wins over the file's own line"
        );
        assert_eq!(
            play(&mut ini, "eor", Interface::Horizon, &[]),
            Interface::Horizon
        );
        assert_eq!(
            ini.to_text(),
            "[UI]\nInterface=Modern\n",
            "a run with no switch keeps nothing for its world"
        );
        assert_eq!(
            world_start(None, Some("eor"), Some(Interface::Classic), false).interface,
            Some(Interface::Classic),
            "no file yet: the default, whatever it is"
        );
        assert_eq!(
            world_start(Some(&ini), None, None, true).interface,
            None,
            "no launcher: the file's own rule"
        );
    }

    #[test]
    fn an_interface_changed_in_game_is_kept_for_that_world_only() {
        use crate::persist::preferences::UserPreferences;
        let mut ini = UserPreferences::parse("[UI]\nInterface=Horizon\n").unwrap();
        play(
            &mut ini,
            "ac1999",
            Interface::Horizon,
            &[Interface::Classic],
        );
        assert_eq!(kept_for_world(&ini, "ac1999"), Some(Interface::Classic));
        assert_eq!(kept_for_world(&ini, "AC1999"), Some(Interface::Classic));
        assert_eq!(kept_for_world(&ini, "eor"), None);
        assert_eq!(
            play(&mut ini, "ac1999", Interface::Horizon, &[]),
            Interface::Classic,
            "the world opens in it next time"
        );
        assert_eq!(
            play(&mut ini, "eor", Interface::Horizon, &[]),
            Interface::Horizon,
            "another world keeps the default"
        );
        // Switching away and back again is still a choice made there.
        play(
            &mut ini,
            "eor",
            Interface::Horizon,
            &[Interface::Modern, Interface::Horizon],
        );
        assert_eq!(kept_for_world(&ini, "eor"), Some(Interface::Horizon));
        assert_eq!(
            ini.to_text(),
            "[UI]\nInterface=Horizon\n[WorldInterface]\nac1999=Classic\neor=Horizon\n"
        );
        assert_eq!(world_key(" Mine.World "), Some("mine_world".into()));
        assert_eq!(world_key("  "), None);
    }

    #[test]
    fn a_new_default_leaves_a_world_with_its_own_choice_alone() {
        use crate::persist::preferences::UserPreferences;
        let mut ini = UserPreferences::default();
        play(
            &mut ini,
            "ac1999",
            Interface::Horizon,
            &[Interface::Classic],
        );
        for default in Interface::ALL {
            assert_eq!(
                play(&mut ini, "ac1999", default, &[]),
                Interface::Classic,
                "{default:?}"
            );
            assert_eq!(
                play(&mut ini, "eor", default, &[]),
                default,
                "an untouched world follows it"
            );
        }
    }

    #[test]
    fn a_world_kept_in_classic_starts_in_the_default_without_classic_files() {
        use crate::persist::preferences::UserPreferences;
        let ini = UserPreferences::parse("[WorldInterface]\nac1999=Classic\neor=Modern\n").unwrap();
        assert_eq!(
            world_start(Some(&ini), Some("ac1999"), Some(Interface::Horizon), false),
            WorldStart {
                interface: Some(Interface::Horizon),
                classic_missing: true
            }
        );
        assert_eq!(
            world_start(Some(&ini), Some("ac1999"), Some(Interface::Horizon), true),
            WorldStart {
                interface: Some(Interface::Classic),
                classic_missing: false
            }
        );
        assert_eq!(
            world_start(Some(&ini), Some("eor"), Some(Interface::Horizon), false).interface,
            Some(Interface::Modern),
            "only the classic interface needs the files"
        );
        assert_eq!(
            classic_missing_notice(Interface::Horizon),
            "Classic needs Classic data files: starting in Horizon."
        );
    }
}
