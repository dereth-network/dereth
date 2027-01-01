//! Use Character-specific Settings: the Client Options page's settings for one character alone.
//!
//! This is this client's own option, not a retail one. It is on the page while a character is in,
//! the first row, and off until the player turns it on for that character. While it is on, what
//! is changed on the page is the character's own: the option store holds it, as it holds every
//! setting in force, and this module holds what everyone else's are ([`shared`]). Turned off, or
//! once the character leaves, the shared settings are in force again, and turned on again the
//! character's own come back.
//!
//! The profile keeps a character's own under a section named for the world and the character
//! ([`section`]), and only those that differ from the shared ones, so a change to a shared setting
//! still reaches every character that has not set it. The interface is not among them, which is
//! kept for each world ([`super::interface`]), nor are the render scale ([`super::render_scale`]) and
//! the two smooth drawing boxes, whose first values are each interface's ([`super::smooth`]).
//!
//! The store changes under the interfaces when the switch is flipped or a character comes or goes,
//! so the host hands each setting that moved to whatever follows it ([`take_moved`]).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::store::{self, convert_to_string};
use crate::persist::preferences::UserPreferences;
use crate::view::PrefValue;

/// The switch, in the option store while a character is in.
pub const USE_CHARACTER_SETTINGS: &str = "Character.UseCharacterSettings";

/// The option's caption, literal text: no string table has one.
pub const CAPTION: &str = "Use Character-specific Settings";

/// The switch's key in a character's section of the profile.
const KEY: &str = "UseCharacterSettings";

/// The settings of the character that is in.
#[derive(Debug)]
struct Character {
    section: String,
    /// Whether the profile has a section for it, or is to get one: the switch was turned on.
    kept: bool,
    on: bool,
    /// The character's own, while the switch is off.
    own: BTreeMap<&'static str, PrefValue>,
    /// While the switch is on, the shared value of every setting the character has set.
    shared: BTreeMap<&'static str, PrefValue>,
}

thread_local! {
    static CHARACTER: RefCell<Option<Character>> = const { RefCell::new(None) };
    /// How often the settings in force were changed for others.
    static CHANGES: Cell<u32> = const { Cell::new(0) };
    /// What moved in the store without the player setting it, for the host to hand on.
    static MOVED: RefCell<Vec<(&'static str, PrefValue)>> = const { RefCell::new(Vec::new()) };
}

/// The section of the profile that keeps the settings of the character `name` of `world`. The mark
/// before a privileged account's character is no part of its name.
#[must_use]
pub fn section(world: &str, name: &str) -> String {
    let plain = |text: &str| -> String {
        text.trim()
            .chars()
            .map(|c| match c {
                '[' | ']' | '/' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect()
    };
    format!(
        "Character/{}/{}",
        plain(world),
        plain(name.trim().trim_start_matches('+'))
    )
}

/// The setting `name`, if it is one a character can have of its own: every one the Client Options
/// page shows in any interface, but the switch itself, the interface, the render scale and the
/// smooth drawing boxes.
fn covered(name: &str) -> Option<&'static str> {
    if [
        USE_CHARACTER_SETTINGS,
        super::interface::INTERFACE,
        super::render_scale::RENDER_SCALE,
        super::smooth::SMOOTH_ANIMATION,
        super::smooth::SMOOTH_MOVEMENT,
    ]
    .iter()
    .any(|n| n.eq_ignore_ascii_case(name))
    {
        return None;
    }
    settings().find(|n| n.eq_ignore_ascii_case(name))
}

/// Every setting on the Client Options page.
fn settings() -> impl Iterator<Item = &'static str> {
    use super::sheet::{page, PageId, Value};
    page(PageId::Client)
        .headings
        .iter()
        .flat_map(|h| h.rows)
        .flat_map(|r| {
            let volume = match r.value {
                Value::Sound { volume, .. } => Some(volume),
                _ => None,
            };
            [r.preference(), volume]
        })
        .flatten()
}

/// What `ini` has for `key` in `section`.
fn words(ini: &UserPreferences, section: &str, key: &str) -> Option<String> {
    let key = UserPreferences::key(section, key);
    ini.entries
        .iter()
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(&key))
        .map(|(_, v)| v.trim().to_owned())
}

/// The character `name` of `world` is in: its switch joins the page, and its own settings come into
/// force if `ini`, the profile as it is now, has the switch on.
pub fn enter(world: &str, name: &str, ini: Option<&UserPreferences>) {
    leave();
    let section = section(world, name);
    let read = |key: &str| words(ini?, &section, key);
    let own = settings()
        .filter_map(covered)
        .filter_map(|n| Some((n, store::parse(n, &read(n)?)?)))
        .collect();
    let on = read(KEY).and_then(|v| store::parse_bool(&v)) == Some(true);
    let kept = read(KEY).is_some();
    CHARACTER.set(Some(Character {
        section,
        kept,
        on: false,
        own,
        shared: BTreeMap::new(),
    }));
    store::register_preference(
        USE_CHARACTER_SETTINGS,
        PrefValue::Bool(false),
        store::DataType::Bool,
    );
    if on {
        turn(true);
    }
}

/// The character has left: the shared settings are in force, and the switch is off the page. What
/// the character set is to be saved first ([`store::save_into`]).
pub fn leave() {
    turn(false);
    if CHARACTER.take().is_some() {
        CHANGES.set(CHANGES.get().wrapping_add(1));
    }
    store::unregister_preference(USE_CHARACTER_SETTINGS);
}

/// Run `f` with the settings of the character that is in put away, and bring them back into force
/// after it, those not saved yet included. For what reads the shared settings into the store
/// again, or starts the store over, while a character is in. Nothing moves for whoever follows
/// the settings ([`take_moved`]): the same ones are in force after it as before.
pub fn put_away_for<T>(f: impl FnOnce() -> T) -> T {
    let moved = MOVED.take();
    let on = CHARACTER.with_borrow(|c| c.as_ref().is_some_and(|c| c.on));
    turn(false);
    let away = CHARACTER.take();
    store::unregister_preference(USE_CHARACTER_SETTINGS);
    let done = f();
    if let Some(away) = away {
        CHARACTER.set(Some(away));
        store::register_preference(
            USE_CHARACTER_SETTINGS,
            PrefValue::Bool(false),
            store::DataType::Bool,
        );
        if on {
            turn(true);
        }
    }
    MOVED.set(moved);
    done
}

/// The store starts over with nothing registered: so does this.
pub(super) fn forget() {
    CHARACTER.set(None);
    MOVED.take();
}

/// Turn the switch. False, and nothing done, while no character is in.
pub(super) fn turn(on: bool) -> bool {
    let Some(change) = CHARACTER.with_borrow_mut(|c| {
        let c = c.as_mut()?;
        if c.on == on {
            return Some(Vec::new());
        }
        c.kept = true;
        if on {
            c.on = true;
            return Some(std::mem::take(&mut c.own).into_iter().collect());
        }
        c.own = own(c).into_iter().collect();
        c.on = false;
        Some(std::mem::take(&mut c.shared).into_iter().collect())
    }) else {
        return false;
    };
    for (name, value) in change {
        let Some(was) = store::inq_value(name) else {
            continue;
        };
        if on {
            note_set(name, &was);
        }
        if was != value && store::put(name, value.clone()) {
            MOVED.with_borrow_mut(|m| m.push((name, value)));
        }
    }
    store::put(USE_CHARACTER_SETTINGS, PrefValue::Bool(on));
    CHANGES.set(CHANGES.get().wrapping_add(1));
    true
}

/// The setting `name` is about to be set and holds `was`: the shared value, if the character that
/// is in has not set it before.
pub(super) fn note_set(name: &str, was: &PrefValue) {
    CHARACTER.with_borrow_mut(|c| {
        if let Some(c) = c.as_mut().filter(|c| c.on) {
            if let Some(name) = covered(name) {
                c.shared.entry(name).or_insert_with(|| was.clone());
            }
        }
    });
}

/// The shared value of `name` while the character that is in may have another.
#[must_use]
pub fn shared(name: &str) -> Option<PrefValue> {
    CHARACTER.with_borrow(|c| {
        c.as_ref()?
            .shared
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    })
}

/// The settings of `c`'s that differ from the shared ones, as the profile writes them.
fn own(c: &Character) -> Vec<(&'static str, PrefValue)> {
    if !c.on {
        return c.own.iter().map(|(n, v)| (*n, v.clone())).collect();
    }
    c.shared
        .iter()
        .filter_map(|(name, shared)| {
            let now = store::inq_value(name)?;
            (convert_to_string(name, &now) != convert_to_string(name, shared))
                .then_some((*name, now))
        })
        .collect()
}

/// Write the settings of the character that is in into `ini`: its switch, and its own settings
/// where they differ from the shared ones. A character that never turned the switch on gets no
/// section.
pub fn save_into(ini: &mut UserPreferences) {
    CHARACTER.with_borrow(|c| {
        let Some(c) = c.as_ref().filter(|c| c.kept) else {
            return;
        };
        ini.write_profile_string(&c.section, KEY, if c.on { "True" } else { "False" });
        let own = own(c);
        for name in settings()
            .filter_map(covered)
            .filter(|n| store::is_registered(n))
        {
            match own.iter().find(|(n, _)| *n == name) {
                // Words that say the same stay: a resolution this screen does not offer has none
                // of its own.
                Some((_, v))
                    if words(ini, &c.section, name)
                        .and_then(|w| store::parse(name, &w))
                        .is_some_and(|held| held == *v) => {}
                Some((_, v)) => {
                    ini.write_profile_string(&c.section, name, &convert_to_string(name, v));
                }
                None => ini.remove_profile_string(&c.section, name),
            }
        }
    });
}

/// Whether the character that is in has settings [`save_into`] writes.
#[must_use]
pub fn to_save() -> bool {
    CHARACTER.with_borrow(|c| c.as_ref().is_some_and(|c| c.kept))
}

/// Whether the character that is in is `name` of `world`.
#[must_use]
pub fn is_in(world: &str, name: &str) -> bool {
    CHARACTER.with_borrow(|c| {
        c.as_ref()
            .is_some_and(|c| c.section == section(world, name))
    })
}

/// Whether a character is in.
#[must_use]
pub fn anyone_in() -> bool {
    CHARACTER.with_borrow(Option::is_some)
}

/// A count that changes whenever the settings in force become others: the switch was turned, or a
/// character came or left. A page that keeps its own copy reads the store again when it changes.
#[must_use]
pub fn changes() -> u32 {
    CHANGES.get()
}

/// Each setting that moved in the store since the last call without the player setting it, with
/// the value it moved to, in the order they moved.
#[must_use]
pub fn take_moved() -> Vec<(&'static str, PrefValue)> {
    MOVED.take()
}

#[cfg(test)]
mod tests {
    use super::super::names::{
        CAMERA_STIFFNESS, DISPLAY_RENDER_SCALE, INTERFACE_SOUND_VOLUME, SOUND_VOLUME,
    };
    use super::store::{clear, init, inq_value, is_registered, note_read, save_into, set_value};
    use super::*;

    const PROFILE: &str = "[Sound]\nSoundVolume=0.90\n[Camera]\nStiffness=0.80\n";

    fn parsed(text: &str) -> UserPreferences {
        UserPreferences::parse(text).expect("the ini parses")
    }

    /// The store as a client that read `ini` has it.
    fn started(ini: &UserPreferences) {
        init();
        store::load(ini);
        note_read();
    }

    fn volume() -> Option<PrefValue> {
        inq_value(SOUND_VOLUME)
    }

    fn turn_to(on: bool) {
        assert!(set_value(USE_CHARACTER_SETTINGS, PrefValue::Bool(on)));
    }

    /// The switch is there while a character is in and off to begin with; on, what is changed is
    /// that character's alone, and its section of the profile names only what differs; off again,
    /// or with another character in, the shared settings are in force.
    ///
    /// Behaviour: options.client-page.a-character-has-settings-of-its-own
    #[test]
    fn a_change_made_with_the_switch_on_is_that_characters_alone() {
        let mut file = parsed(PROFILE);
        started(&file);
        assert!(!set_value(USE_CHARACTER_SETTINGS, PrefValue::Bool(true)));
        enter("Frostfell", "+Asha", Some(&file));
        assert_eq!(
            inq_value(USE_CHARACTER_SETTINGS),
            Some(PrefValue::Bool(false))
        );
        save_into(&mut file);
        assert!(!file.to_text().contains("[Character"), "never turned on");

        turn_to(true);
        assert!(set_value(SOUND_VOLUME, PrefValue::Float(0.3)));
        // Set to what everyone has: nothing of its own.
        assert!(set_value(CAMERA_STIFFNESS, PrefValue::Float(0.5)));
        assert!(set_value(CAMERA_STIFFNESS, PrefValue::Float(0.8)));
        assert_eq!(shared(SOUND_VOLUME), Some(PrefValue::Float(0.9)));
        save_into(&mut file);
        assert_eq!(file.get("Sound.SoundVolume"), Some("0.90"));
        let text = file.to_text();
        assert!(
            text.contains(
                "[Character/Frostfell/Asha]\nUseCharacterSettings=True\nSound.SoundVolume=0.30\n"
            ),
            "{text}"
        );
        assert!(!text.contains("Camera.Stiffness"), "{text}");
        assert!(
            !text.contains("[Character]"),
            "the switch is no setting of everyone's"
        );

        turn_to(false);
        assert_eq!(volume(), Some(PrefValue::Float(0.9)));
        turn_to(true);
        assert_eq!(volume(), Some(PrefValue::Float(0.3)), "its own come back");

        // The same name on another world is another character.
        enter("Darktide", "Asha", Some(&file));
        assert_eq!(volume(), Some(PrefValue::Float(0.9)));
        assert_eq!(
            inq_value(USE_CHARACTER_SETTINGS),
            Some(PrefValue::Bool(false))
        );
        leave();
        assert!(!is_registered(USE_CHARACTER_SETTINGS));

        // The next run: its own once it is in, and everyone's until then.
        started(&file);
        assert_eq!(volume(), Some(PrefValue::Float(0.9)));
        enter("frostfell", "asha", Some(&file));
        assert_eq!(volume(), Some(PrefValue::Float(0.3)));
        assert_eq!(take_moved(), [(SOUND_VOLUME, PrefValue::Float(0.3))]);
        leave();
        assert_eq!(take_moved(), [(SOUND_VOLUME, PrefValue::Float(0.9))]);
        clear();
    }

    /// A shared setting changed later reaches a character that has not set it, and a setting put
    /// back to the shared value is no longer the character's.
    ///
    /// Behaviour: options.client-page.a-character-has-settings-of-its-own
    #[test]
    fn a_shared_change_reaches_every_setting_the_character_has_not_changed() {
        let mut file = parsed(PROFILE);
        started(&file);
        enter("Frostfell", "Asha", Some(&file));
        turn_to(true);
        assert!(set_value(SOUND_VOLUME, PrefValue::Float(0.3)));
        save_into(&mut file);

        // Another character changes the shared ones.
        enter("Frostfell", "Bron", Some(&file));
        assert!(set_value(CAMERA_STIFFNESS, PrefValue::Float(0.2)));
        assert!(set_value(SOUND_VOLUME, PrefValue::Float(0.6)));
        save_into(&mut file);
        assert_eq!(file.get("Camera.Stiffness"), Some("0.20"));
        assert_eq!(file.get("Sound.SoundVolume"), Some("0.60"));

        enter("Frostfell", "Asha", Some(&file));
        assert_eq!(inq_value(CAMERA_STIFFNESS), Some(PrefValue::Float(0.2)));
        assert_eq!(volume(), Some(PrefValue::Float(0.3)));
        assert!(set_value(SOUND_VOLUME, PrefValue::Float(0.6)));
        save_into(&mut file);
        assert!(!file.to_text().contains("Sound.SoundVolume"));

        // Turned off, what it had is kept for the next time.
        assert!(set_value(SOUND_VOLUME, PrefValue::Float(0.1)));
        turn_to(false);
        save_into(&mut file);
        assert!(file.to_text().contains(
            "[Character/Frostfell/Asha]\nUseCharacterSettings=False\nSound.SoundVolume=0.10\n"
        ));
        assert_eq!(file.get("Sound.SoundVolume"), Some("0.60"));
        clear();
    }

    /// While a character is in, the shared settings can be read again and the store started over,
    /// as when a window opens on a session that had none: the character's own are in force after
    /// it, one not saved yet too, and what was read is everyone's.
    ///
    /// Behaviour: options.client-page.a-character-has-settings-of-its-own
    #[test]
    fn a_character_keeps_its_settings_when_the_store_starts_over_under_it() {
        let file = parsed(PROFILE);
        started(&file);
        enter("Frostfell", "Asha", Some(&file));
        turn_to(true);
        assert!(set_value(SOUND_VOLUME, PrefValue::Float(0.3)));
        put_away_for(|| {
            assert_eq!(volume(), Some(PrefValue::Float(0.9)));
            assert!(!is_registered(USE_CHARACTER_SETTINGS));
            started(&parsed("[Sound]\nSoundVolume=0.70\n"));
        });
        assert!(is_in("Frostfell", "Asha"));
        assert_eq!(volume(), Some(PrefValue::Float(0.3)));
        assert_eq!(shared(SOUND_VOLUME), Some(PrefValue::Float(0.7)));
        assert!(take_moved().is_empty(), "the same are in force as before");
        turn_to(false);
        assert_eq!(volume(), Some(PrefValue::Float(0.7)));
        turn_to(true);
        // A resolution this screen does not offer keeps its words.
        let mut wide = parsed(
            "[Character/Frostfell/Asha]\nUseCharacterSettings=True\nDisplay.Resolution=3441x1441\n",
        );
        enter("Frostfell", "Asha", Some(&wide));
        save_into(&mut wide);
        assert!(wide.to_text().contains("\nDisplay.Resolution=3441x1441\n"));

        // Nobody in, nothing to bring back.
        leave();
        put_away_for(|| ());
        assert!(!anyone_in());
        assert!(!is_registered(USE_CHARACTER_SETTINGS));
        clear();
    }

    /// Every setting of the page can be a character's, each paired volume with its box, but the
    /// switch, the interface, which is kept for each world, and the render scale.
    ///
    /// Behaviour: options.client-page.a-character-has-settings-of-its-own
    #[test]
    fn the_interface_and_the_render_scale_stay_everyones() {
        init();
        super::super::render_scale::register(100);
        enter("Frostfell", "Asha", None);
        turn_to(true);
        for name in [super::super::interface::INTERFACE, DISPLAY_RENDER_SCALE] {
            let Some(PrefValue::Int(was)) = inq_value(name) else {
                panic!("{name} is a number");
            };
            assert!(set_value(name, PrefValue::Int(was + 1)));
            assert_eq!(shared(name), None, "{name}");
        }
        assert!(set_value(INTERFACE_SOUND_VOLUME, PrefValue::Float(0.25)));
        assert!(shared(INTERFACE_SOUND_VOLUME).is_some());
        clear();
        assert!(!anyone_in(), "a store that starts over has no character in");
    }
}
