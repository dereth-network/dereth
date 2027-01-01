//! A person's own test characters: the recipe of each in a file of a folder (`<Name>.toml`), and
//! what a month that was played knows of those that were made in it.

use std::path::{Path, PathBuf};

use dereth_progression::order::Made;

use crate::recipe::{valid_name, Recipe, RECIPE_VERSION};
use crate::who::NAME;
use crate::whole;

/// The folder of a month's in which what was made of each character is.
pub(crate) const CHARACTERS: &str = "characters";

/// What the file of a character that was deleted is called after its name.
const DELETED: &str = "toml.deleted";

/// One of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    /// What it is, or why its file can't be read.
    pub recipe: Result<Recipe, String>,
}

/// Where `month`, the folder of a month that was played, has what became of the character `name`.
pub(crate) fn notes(month: &Path, name: &str) -> PathBuf {
    match name {
        NAME => month.join("who"),
        _ => month.join(CHARACTERS).join(name),
    }
}

/// What the character `name` was made as in the month whose folder is `month`, if it was.
#[must_use]
pub fn made(month: &Path, name: &str) -> Option<Made> {
    let at = notes(month, name).join("made.json");
    serde_json::from_slice(&std::fs::read(at).ok()?).ok()
}

/// Has the character `name` made anew when the month whose folder is `month` is played next.
///
/// # Errors
/// A file that can't be taken away.
pub fn reset(month: &Path, name: &str) -> Result<(), String> {
    match std::fs::remove_file(notes(month, name).join("made.json")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("couldn't reset {name}: {e}"))
        }
        _ => Ok(()),
    }
}

/// Whether a character can be called `name`: `Err` says why not.
///
/// # Errors
/// What is wrong with it, as a person reads it.
pub fn check(name: &str) -> Result<(), String> {
    if !valid_name(name) {
        return Err("Use 3 to 24 letters and spaces.".to_owned());
    }
    if name.eq_ignore_ascii_case(NAME) {
        return Err(format!("{NAME} is the character you already have."));
    }
    Ok(())
}

/// The file of the character `name` in `folder`.
fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.toml"))
}

fn read(at: &Path) -> Result<Recipe, String> {
    let text = std::fs::read_to_string(at).map_err(|e| e.to_string())?;
    let recipe: Recipe = toml::from_str(&text).map_err(|e| e.message().to_owned())?;
    if recipe.version != RECIPE_VERSION {
        return Err("it was saved by a later version of Lyceum".to_owned());
    }
    Ok(recipe)
}

/// The characters whose files are in `folder`, by their names. One that is called as the one
/// everybody has isn't among them: a month's server can't have both.
#[must_use]
pub fn members(folder: &Path) -> Vec<Member> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let named = all.filter_map(|e| {
        let at = e.path();
        let name = at.file_stem()?.to_str()?.to_owned();
        let is = at.extension().is_some_and(|x| x == "toml") && check(&name).is_ok();
        is.then(|| Member {
            recipe: read(&at),
            name,
        })
    });
    let mut out: Vec<Member> = named.collect();
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

/// Keeps `recipe` as the character `name` in `folder`.
///
/// # Errors
/// A name no character can have, or a file that can't be written.
pub fn keep(folder: &Path, name: &str, recipe: &Recipe) -> Result<(), String> {
    check(name)?;
    let said = |e: std::io::Error| format!("couldn't save {name}: {e}");
    std::fs::create_dir_all(folder).map_err(said)?;
    // Whole at once: a file that is only half there would be a character lost.
    whole::replace(&file(folder, name), &recipe.text()?).map_err(said)
}

/// Makes the character `name` of `recipe` in `folder`. One called so before is another: in the
/// months that were `played` nothing is known of it any more.
///
/// # Errors
/// A name no character can have or one has already, or a file that can't be written.
pub fn add(folder: &Path, played: &Path, name: &str, recipe: &Recipe) -> Result<(), String> {
    let same = |m: &Member| m.name.eq_ignore_ascii_case(name);
    if members(folder).iter().any(same) {
        return Err(format!("There is already a character called {name}."));
    }
    check(name)?;
    for month in std::fs::read_dir(played).into_iter().flatten().flatten() {
        reset(&month.path(), name)?;
    }
    keep(folder, name, recipe)
}

/// Deletes the character `name` of `folder`, so that it can be put [`back`].
///
/// # Errors
/// A file that can't be taken away.
pub fn delete(folder: &Path, name: &str) -> Result<(), String> {
    let at = file(folder, name);
    let to = at.with_extension(DELETED);
    std::fs::rename(&at, to).map_err(|e| format!("couldn't delete {name}: {e}"))
}

/// Puts the character `name` back that was deleted last.
///
/// # Errors
/// There is another one of that name by now, or the file can't be put back.
pub fn back(folder: &Path, name: &str) -> Result<(), String> {
    let at = file(folder, name);
    if at.exists() {
        return Err(format!("There is already a character called {name}."));
    }
    let from = at.with_extension(DELETED);
    std::fs::rename(from, &at).map_err(|e| format!("couldn't bring back {name}: {e}"))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a person's own test characters)
    use super::*;

    /// A folder that goes with the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let at = format!("lyceum-cast-{name}-{}", std::process::id());
            let at = std::env::temp_dir().join(at);
            let _ = std::fs::remove_dir_all(&at);
            Self(at)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn at(level: u32) -> Recipe {
        Recipe {
            level,
            ..Recipe::default()
        }
    }

    #[test]
    fn a_character_is_kept_listed_deleted_and_put_back_as_it_was() {
        let all = Folder::new("kept");
        let (folder, played) = (all.0.join("characters"), all.0.join("played"));
        let names = || -> Vec<String> { members(&folder).into_iter().map(|m| m.name).collect() };
        assert!(names().is_empty());
        add(&folder, &played, "Test Mage", &at(30)).unwrap();
        add(&folder, &played, "dara", &at(80)).unwrap();
        assert_eq!(names(), ["dara", "Test Mage"]);
        assert!(add(&folder, &played, "Dara", &at(1)).is_err());
        keep(&folder, "dara", &at(81)).unwrap();
        assert_eq!(members(&folder)[0].recipe, Ok(at(81)));
        delete(&folder, "dara").unwrap();
        assert_eq!(names(), ["Test Mage"]);
        back(&folder, "dara").unwrap();
        assert_eq!(members(&folder)[0].recipe, Ok(at(81)));
        // Deleted, and another made of its name: it isn't put in the place of that.
        delete(&folder, "dara").unwrap();
        add(&folder, &played, "dara", &at(5)).unwrap();
        assert!(back(&folder, "dara").is_err());
        assert_eq!(members(&folder)[0].recipe, Ok(at(5)));
    }

    #[test]
    fn a_character_that_cant_be_kept_leaves_nothing_half_done() {
        let all = Folder::new("whole");
        // Something else has its place.
        std::fs::create_dir_all(all.0.join("dara.toml/in the way")).unwrap();
        let said = keep(&all.0, "dara", &at(80)).unwrap_err();
        assert!(said.starts_with("couldn't save dara: "), "{said}");
        let left = std::fs::read_dir(&all.0).unwrap().flatten();
        let left: Vec<_> = left.map(|f| f.file_name()).collect();
        assert_eq!(left, ["dara.toml"]);
    }

    #[test]
    fn names_no_server_or_folder_takes_are_refused_and_what_cant_be_read_is_said() {
        for name in [
            "", "Al", "Builder", "builder", "../up", "a\"b c", "CON", " Dara",
        ] {
            assert!(check(name).is_err(), "{name:?}");
        }
        let all = Folder::new("names");
        std::fs::create_dir_all(&all.0).unwrap();
        for (name, text) in [
            (
                "Builder.toml",
                "version = 2\nlevel = 1\narchetype = \"archer\"\n",
            ),
            (
                "Later One.toml",
                "version = 9\nlevel = 1\narchetype = \"archer\"\n",
            ),
            ("Broken.toml", "level = \"high\"\n"),
            ("notes.txt", "x"),
        ] {
            std::fs::write(all.0.join(name), text).unwrap();
        }
        let there = members(&all.0);
        let names: Vec<_> = there.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Broken", "Later One"]);
        assert!(there.iter().all(|m| m.recipe.is_err()));
    }

    #[test]
    fn what_a_month_knows_of_a_character_is_forgotten_when_it_is_reset_or_is_another() {
        let all = Folder::new("months");
        let (folder, played) = (all.0.join("characters"), all.0.join("played"));
        let note = |month: &str| {
            let at = notes(&played.join(month), "Dara");
            std::fs::create_dir_all(&at).unwrap();
            let made = r#"{"version":1,"hash":"h","name":"Dara","id":1,"level":20}"#;
            std::fs::write(at.join("made.json"), made).unwrap();
        };
        let level = |month: &str| made(&played.join(month), "Dara").map(|m| m.level);
        ["may", "june"].iter().for_each(|m| note(m));
        reset(&played.join("may"), "Dara").unwrap();
        reset(&played.join("may"), "Dara").unwrap();
        assert_eq!((level("may"), level("june")), (None, Some(20)));
        add(&folder, &played, "Dara", &at(1)).unwrap();
        assert_eq!(level("june"), None);
    }
}
