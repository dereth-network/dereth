//! Players of other worlds: how this client shows the people a world brings in from the other
//! worlds of the Dereth Network.
//!
//! A world shows a player of a linked world who stands in it as a player under one of the
//! network's stand-in ids ([`STAND_IN_IDS`]), named with the player's address, `Name@world`. The
//! id alone does not tell one: some servers number their own passing objects, monsters, corpses
//! and missiles among them, in the same block. It takes the id, the player flag and the address
//! together ([`is_player_of_another_world`]), and an object that is not one is drawn, chosen and
//! heard as ever, whatever the option says.
//!
//! Every client sees the same object; this client chooses how to draw it.
//! [`PLAYERS_OF_OTHER_WORLDS`] holds a value of [`Look`]: Solid, as the world sent them (at
//! first); Faded, see-through, and never less see-through than the world made them; Hidden, not
//! drawn, off the radar and out of reach of selection, while what they say still reaches the chat.
//! Whatever the choice, their names keep the address, with the world half set apart where an
//! interface draws names itself ([`split_address`]).
//!
//! What a player of another world holds (a wand, a weapon, a shield) is an object of its own held
//! by it, and the choice applies to it as to its holder: it is decided by what holds the object,
//! not by the object's id.
//!
//! It is this client's own option, not a retail one, and it belongs to no interface: every
//! interface's Client Options page shows it, under Display, and it is saved in the profile like
//! any other. The world reads it every frame, so a change applies at once. Nothing sent to the
//! world changes, so Hidden hides them on this screen only: they still see and hear the player,
//! which the note ([`NOTE`]) and a line in the chat ([`HIDDEN_LINE`]) say.

use crate::view::PrefValue;
use dereth_primitives::ObjectId;

/// `[Display] PlayersOfOtherWorlds`: how players of other worlds are drawn.
pub const PLAYERS_OF_OTHER_WORLDS: &str = crate::options::names::DISPLAY_PLAYERS_OF_OTHER_WORLDS;

/// The option's caption, literal text like its choices: no string table has one.
pub const CAPTION: &str = "Players of Other Worlds";

/// What the option does, where a page explains it.
pub const NOTE: &str = "How players from other worlds are drawn. Hidden only hides them on your \
                        screen: they still see and hear you, and you still hear them. Type @dn \
                        phase off to stop both.";

/// The line the chat shows when the player changes the option to Hidden: that it hides them on
/// this screen and nowhere else, and what to type instead.
pub const HIDDEN_LINE: &str = "Players of other worlds are hidden on your screen. They can still \
                               see and hear you: type @dn phase off to stop that.";

/// The ids a world gives the network's remote correspondents, a player of another world standing
/// in it among them. An id here does not by itself make an object one: some servers number their
/// own passing objects, monsters, corpses and missiles among them, from the same number up.
pub const STAND_IN_IDS: std::ops::RangeInclusive<u32> = 0x6000_0001..=0x6EFF_FFFF;

/// How see-through Faded draws a player of another world: half.
pub const FADED_TRANSLUCENCY: f32 = 0.5;

/// Whether the object a world describes under `id`, as a player or not (`player`) and named
/// `name`, is a player of another world: a network stand-in id, a player, and an address for a
/// name, all three.
#[must_use]
pub fn is_player_of_another_world(id: ObjectId, player: bool, name: &str) -> bool {
    player && STAND_IN_IDS.contains(&id.0) && split_address(name).is_some()
}

/// How players of other worlds are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Look {
    /// As the world sent them.
    #[default]
    Solid,
    /// See-through, never less than the world made them.
    Faded,
    /// Not drawn, off the radar and out of selection.
    Hidden,
}

impl Look {
    /// Every choice, in the order the options list them.
    pub const ALL: [Self; 3] = [Self::Solid, Self::Faded, Self::Hidden];

    /// The preference value.
    #[must_use]
    pub const fn value(self) -> i32 {
        match self {
            Self::Solid => 0,
            Self::Faded => 1,
            Self::Hidden => 2,
        }
    }

    /// The choice a preference value names; anything else is Solid.
    #[must_use]
    pub const fn from_value(v: i32) -> Self {
        match v {
            1 => Self::Faded,
            2 => Self::Hidden,
            _ => Self::Solid,
        }
    }

    /// Its name, as the options list it and the preferences file holds it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Faded => "Faded",
            Self::Hidden => "Hidden",
        }
    }

    /// The choice the store holds now: Solid where it holds none.
    #[must_use]
    pub fn chosen() -> Self {
        match super::store::inq_value(PLAYERS_OF_OTHER_WORLDS) {
            Some(PrefValue::Int(v)) => Self::from_value(v),
            _ => Self::Solid,
        }
    }

    /// Whether this choice keeps a player of another world, and what one holds, out of the
    /// world's picture, radar and selection: Hidden does.
    #[must_use]
    pub fn hides(self) -> bool {
        self == Self::Hidden
    }

    /// How see-through this choice draws a player of another world, and what one holds, when the
    /// world made it `translucency`: Faded raises it to [`FADED_TRANSLUCENCY`], and nothing is
    /// ever drawn more solid than the world made it.
    #[must_use]
    pub fn translucency(self, translucency: f32) -> f32 {
        if self == Self::Faded {
            translucency.max(FADED_TRANSLUCENCY)
        } else {
            translucency
        }
    }
}

/// An address, `Name@world`, as its two halves: the name, and the world with its `@`
/// (`("Bob", "@coldeve")`), for an interface that sets a player of another world's world apart.
/// `None` for a name that is not one name, one `@` and one world.
#[must_use]
pub fn split_address(name: &str) -> Option<(&str, &str)> {
    let at = name.find('@')?;
    let (who, world) = name.split_at(at);
    (!who.is_empty() && world.len() > 1 && !world[1..].contains('@')).then_some((who, world))
}

/// The value a preferences-file string stands for; `None` for another name or a word it cannot
/// read. A plain number is read as the value.
#[must_use]
pub fn parse_value(name: &str, raw: &str) -> Option<i32> {
    if !name.eq_ignore_ascii_case(PLAYERS_OF_OTHER_WORLDS) {
        return None;
    }
    if let Ok(v) = raw.trim().parse::<i32>() {
        return Some(Look::from_value(v).value());
    }
    let word = raw.trim();
    Look::ALL
        .iter()
        .find(|c| c.label().eq_ignore_ascii_case(word))
        .map(|c| c.value())
}

/// How the store's save writes the value; `None` for any other name.
#[must_use]
pub fn convert_to_string(name: &str, v: &PrefValue) -> Option<String> {
    if !name.eq_ignore_ascii_case(PLAYERS_OF_OTHER_WORLDS) {
        return None;
    }
    match v {
        PrefValue::Int(i) => Some(Look::from_value(*i).label().to_owned()),
        _ => None,
    }
}

/// The choices an options list shows; `None` for any other name.
#[must_use]
pub fn choice_rows(name: &str) -> Option<Vec<super::store::Choice>> {
    if !name.eq_ignore_ascii_case(PLAYERS_OF_OTHER_WORLDS) {
        return None;
    }
    Some(
        Look::ALL
            .iter()
            .map(|c| super::store::Choice {
                label: c.label().to_owned(),
                value: c.value(),
            })
            .collect(),
    )
}

/// Register the option in the option value store, Solid.
pub fn register() -> usize {
    usize::from(super::store::register_preference(
        PLAYERS_OF_OTHER_WORLDS,
        PrefValue::Int(Look::Solid.value()),
        super::store::DataType::UInt,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::interface::Interface;
    use crate::options::{sheet, store};
    use crate::persist::preferences::UserPreferences;

    /// Every interface's Client Options page has the option under Display, a drop-down of Solid,
    /// Faded and Hidden, Solid at first and after Defaults.
    ///
    /// Behaviour: presentation.other-worlds.the-option-is-on-every-interface-s-page-solid-at-first
    #[test]
    fn every_interface_s_page_has_the_option_under_display_solid_at_first() {
        use crate::options::config::PrefValueConst::Int;
        store::init();
        for face in [Interface::Classic, Interface::Modern, Interface::Horizon] {
            let display = sheet::headings_for(sheet::PageId::Client, face)
                .find(|(h, _)| h.title == "Display")
                .expect("the Display heading");
            assert!(
                display
                    .1
                    .iter()
                    .any(|r| r.preference() == Some(PLAYERS_OF_OTHER_WORLDS)),
                "{face:?}"
            );
            let defaults = sheet::defaults(sheet::PageId::Client, face);
            assert!(
                defaults.contains(&(PLAYERS_OF_OTHER_WORLDS, Int(0))),
                "{face:?}"
            );
        }
        let row = sheet::row_of_preference(sheet::PageId::Client, PLAYERS_OF_OTHER_WORLDS)
            .expect("the row");
        assert_eq!(row.caption, "Players of Other Worlds");
        assert_eq!(row.value, sheet::Value::Menu(PLAYERS_OF_OTHER_WORLDS));
        assert_eq!(
            store::choice_rows(PLAYERS_OF_OTHER_WORLDS)
                .unwrap()
                .into_iter()
                .map(|c| (c.label, c.value))
                .collect::<Vec<_>>(),
            [
                ("Solid".to_owned(), 0),
                ("Faded".to_owned(), 1),
                ("Hidden".to_owned(), 2)
            ]
        );
        store::clear();
    }

    /// Solid in a fresh store and in one that does not hold it; changed, it is saved in the
    /// profile's `[Display]` section in words, and a profile read back brings it back.
    ///
    /// Behaviour: presentation.other-worlds.the-option-is-on-every-interface-s-page-solid-at-first
    #[test]
    fn the_option_starts_solid_and_a_saved_profile_brings_a_change_back() {
        store::clear();
        assert_eq!(Look::chosen(), Look::Solid, "a store without the option");
        store::init();
        assert_eq!(
            store::inq_value(PLAYERS_OF_OTHER_WORLDS),
            Some(PrefValue::Int(0))
        );
        assert_eq!(register(), 0, "registered once");

        assert!(store::set_value(
            PLAYERS_OF_OTHER_WORLDS,
            PrefValue::Int(Look::Hidden.value())
        ));
        assert_eq!(Look::chosen(), Look::Hidden);
        let text = store::save().to_text();
        let display = text
            .split("[Display]\r\n")
            .nth(1)
            .and_then(|s| s.split("\r\n[").next())
            .unwrap_or_else(|| panic!("no [Display] section: {text}"));
        assert!(
            display.contains("PlayersOfOtherWorlds=Hidden\r\n"),
            "{display}"
        );

        store::init();
        assert_eq!(Look::chosen(), Look::Solid);
        let ini = UserPreferences::parse(&text).expect("the saved profile parses");
        store::load(&ini);
        assert_eq!(Look::chosen(), Look::Hidden);
        store::clear();
    }

    /// The choice reads its words and numbers and writes its word.
    ///
    /// Behaviour: none (the option's own spelling).
    #[test]
    fn the_choice_reads_its_words_and_numbers_and_writes_its_word() {
        for (word, value) in [
            ("Solid", Some(0)),
            (" faded ", Some(1)),
            ("HIDDEN", Some(2)),
            ("2", Some(2)),
            ("9", Some(0)),
            ("ghostly", None),
        ] {
            assert_eq!(
                parse_value("display.playersofotherworlds", word),
                value,
                "{word}"
            );
        }
        assert_eq!(parse_value("Display.FullScreen", "Hidden"), None);
        assert_eq!(
            convert_to_string(PLAYERS_OF_OTHER_WORLDS, &PrefValue::Int(1)).as_deref(),
            Some("Faded")
        );
        assert_eq!(convert_to_string("Other.Name", &PrefValue::Int(1)), None);
        assert_eq!(choice_rows("Other.Name"), None);
    }

    /// A player of another world is told by its id, its player flag and its name together: a
    /// monster or a corpse a server numbers in the same block is not one, whatever its name, nor
    /// is a player of this world, nor a player under a stand-in id whose name is no address.
    ///
    /// Behaviour: presentation.other-worlds.one-is-told-by-its-id-its-player-flag-and-its-address-together
    #[test]
    fn a_player_of_another_world_is_told_by_its_id_its_player_flag_and_its_address_together() {
        let bob = "Bob@coldeve";
        for (id, player, name, theirs) in [
            (0x6000_0001, true, bob, true),
            (0x6EFF_FFFF, true, bob, true),
            (0x6000_0001, false, "Drudge Prowler", false),
            (0x6000_0001, false, "Corpse of Bob", false),
            (0x6000_0001, false, bob, false),
            (0x6000_0001, true, "Bob", false),
            (0x6000_0001, true, "", false),
            (0x6000_0000, true, bob, false),
            (0x6F00_0000, true, bob, false),
            (0x7000_0000, true, bob, false),
            (0x5000_0001, true, bob, false),
            (0x8000_0001, true, bob, false),
        ] {
            assert_eq!(
                is_player_of_another_world(ObjectId(id), player, name),
                theirs,
                "{id:#X} {player} {name}"
            );
        }
    }

    /// Faded raises the translucency to its own and never lowers what the world gave; Solid and
    /// Hidden leave it, and only Hidden hides.
    ///
    /// Behaviour: presentation.other-worlds.faded-draws-them-see-through-never-more-solid-than-the-world-made-them
    #[test]
    fn faded_raises_the_translucency_and_never_lowers_the_world_s_and_only_hidden_hides() {
        assert_eq!(Look::Faded.translucency(0.0), FADED_TRANSLUCENCY);
        assert_eq!(Look::Faded.translucency(0.8), 0.8, "never lowered");
        for look in [Look::Solid, Look::Hidden] {
            assert_eq!(look.translucency(0.0), 0.0, "{look:?}");
            assert_eq!(look.translucency(0.3), 0.3, "{look:?}");
        }
        assert_eq!(Look::ALL.map(Look::hides), [false, false, true]);
    }

    /// An address splits at its one `@`, the world keeping it; a name that is not an address does
    /// not split.
    ///
    /// Behaviour: presentation.other-worlds.a-name-keeps-its-address-with-the-world-set-apart
    #[test]
    fn an_address_splits_into_the_name_and_the_world() {
        assert_eq!(split_address("Bob@coldeve"), Some(("Bob", "@coldeve")));
        assert_eq!(
            split_address("Sir Bob the Bold@my-world"),
            Some(("Sir Bob the Bold", "@my-world"))
        );
        for name in ["Bob", "@coldeve", "Bob@", "Bob@a@b", ""] {
            assert_eq!(split_address(name), None, "{name}");
        }
    }

    /// Where the option is explained, it says that Hidden hides them on this screen alone and
    /// names the command that stops both seeing and being seen; so does the line the chat shows.
    ///
    /// Behaviour: presentation.other-worlds.choosing-hidden-says-in-the-chat-that-they-still-see-and-hear-the-player
    #[test]
    fn the_note_and_the_chat_line_say_hidden_is_this_screen_only_and_name_the_command() {
        for text in [NOTE, HIDDEN_LINE] {
            for said in ["on your screen", "see and hear you", "@dn phase off"] {
                assert!(text.contains(said), "{said:?} in {text:?}");
            }
        }
        let row = sheet::row_of_preference(sheet::PageId::Client, PLAYERS_OF_OTHER_WORLDS)
            .expect("the row");
        assert_eq!(row.note, Some(NOTE), "the option carries it");
    }
}
