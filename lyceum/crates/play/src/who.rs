//! The character a month is played with: a player of some kind and level, who has things of the
//! month along. The server makes it, with the experience, the skills and the gear a player of
//! that level has.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_progression::order::{Gear, Item, Order, ORDER_VERSION};
use dereth_progression::{Archetype, Extras};
use serde::{Deserialize, Serialize};

use crate::recipe::Recipe;

/// The name of the character a month is played with by a person who made none of their own.
pub const NAME: &str = "Builder";

/// How many things a character can be given.
pub const MOST: usize = 60;

/// How many the server takes of one at most, what it carries for its profession among them.
const TAKEN: usize = 64;

/// Who a month is played as.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Who {
    /// What kind of player: one of [`kinds`], by its id.
    pub kind: String,
    pub level: u32,
    /// Whether creatures leave it alone.
    pub unseen: bool,
    /// The classes of the things it is given.
    #[serde(skip)]
    pub things: Vec<u32>,
    /// The person's own character it is; else it is the one everybody has.
    #[serde(skip)]
    pub own: Option<Arc<Own>>,
}

/// A character of the person's own, as a month has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub name: String,
    /// What it is made as, with nothing the month hasn't got.
    pub recipe: Recipe,
    /// Its heritage, by the creation table's id.
    pub heritage: u32,
    /// What is known by of what its file says, all of it.
    pub mark: String,
    /// It was made in the month before, and goes on as it was left.
    pub goes_on: bool,
}

impl Default for Who {
    fn default() -> Self {
        Self {
            // One every month has the skills of.
            kind: "melee-heavy".to_owned(),
            level: 50,
            unseen: false,
            things: Vec::new(),
            own: None,
        }
    }
}

/// A kind of player there is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub id: String,
    name: String,
    /// The skills it can't be without: of each, the names of those that will do, the first that
    /// the game has before the others.
    needs: Vec<Vec<String>>,
}

impl Kind {
    /// What a person reads in a month whose game has the skills `has` says yes to: a skill in it
    /// goes by the name it has then. `None` when the month lacks one it can't be without.
    #[must_use]
    pub fn called(&self, has: impl Fn(&str) -> bool) -> Option<String> {
        let mut name = self.name.clone();
        for skill in &self.needs {
            let one = skill.iter().find(|s| has(s))?;
            name = name.replace(&spaced(&skill[0]), &spaced(one));
        }
        Some(name)
    }
}

/// `HeavyWeapons` as it is read: `Heavy Weapons`.
fn spaced(skill: &str) -> String {
    let mut out = String::new();
    for c in skill.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// The kinds of player there are.
#[must_use]
pub fn kinds() -> Vec<Kind> {
    let all = dereth_progression::archetypes::builtin().into_iter();
    let names = |skill: &String| skill.split('|').map(str::to_owned).collect();
    all.map(|a| Kind {
        needs: a.plan.specialized.iter().map(names).collect(),
        id: a.id,
        name: a.name,
    })
    .collect()
}

impl Who {
    /// What the character is called.
    #[must_use]
    pub fn name(&self) -> &str {
        self.own.as_ref().map_or(NAME, |o| &o.name)
    }

    /// Whether a month that is played as `now` is played as this says too: a character that goes on
    /// as it was left is the same, whatever it would be made as.
    #[must_use]
    pub fn is_still(&self, now: &Self) -> bool {
        match (&self.own, &now.own) {
            (Some(own), Some(was)) if own.goes_on => {
                own.name == was.name && self.unseen == now.unseen
            }
            _ => self == now,
        }
    }

    /// The things it can have along, those that it has by itself first, and how many of each.
    pub(crate) fn along(&self) -> Vec<Item> {
        let own = self.own.iter().flat_map(|o| &o.recipe.items);
        let own = own.filter_map(|i| {
            let class = i.weenie.trim().parse().ok()?;
            Some(Item {
                class,
                count: i.count,
            })
        });
        let things = self.things.iter().map(|class| Item {
            class: *class,
            count: 1,
        });
        // With all that it carries for its profession it can't have more than the server takes.
        let kit = self.own.as_ref().map_or(0, |o| o.kit().len());
        own.chain(things).take(MOST.min(TAKEN - kit)).collect()
    }

    /// What the server is asked for, with `things` along.
    ///
    /// # Errors
    /// A kind of player there isn't.
    pub(crate) fn order(&self, things: &[Item]) -> Result<Order, String> {
        if let Some(own) = &self.own {
            let recipe = Recipe {
                level: self.level,
                items: Vec::new(),
                ..own.recipe.clone()
            };
            let mut order = recipe.order(None, |_| None)?;
            order.hash.clone_from(&own.mark);
            order.heritage = Some(own.heritage);
            order.gender = Some(recipe.gender.id());
            order.kit = own.kit();
            order.items = things.to_vec();
            return Ok(order);
        }
        let kind = Archetype::named(&self.kind);
        let kind = kind.ok_or_else(|| format!("there's no profession called {}", self.kind))?;
        let mut order = Order {
            version: ORDER_VERSION,
            hash: String::new(),
            level: self.level,
            plan: kind.plan,
            heritage: None,
            gender: None,
            gear: Gear::Level,
            seed: 0,
            items: things.to_vec(),
            kit: Vec::new(),
            place_tier: None,
            slots: BTreeMap::new(),
            extras: Extras::default(),
        };
        // The server says this again of the character it made, so it is known whether that is still
        // the one that is asked for.
        order.hash = digest(&serde_json::to_string(&order).map_err(|e| e.to_string())?);
        Ok(order)
    }
}

impl Own {
    /// What it carries for its profession.
    fn kit(&self) -> Vec<Item> {
        self.recipe.kit_items(|_| true)
    }
}

/// A number made of all of `text`, as text: another for another text, and the same in every
/// version of the editor.
pub(crate) fn digest(text: &str) -> String {
    let all = text.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |all, b| {
        (all ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)
    });
    format!("{all:016x}")
}

/// Which of `things` a character can be given together, asking `fits` of some at a time: all of
/// them, or all but those it is refused with. In their order. It is asked with none along too when
/// there are none, so that why a character is refused is known before it is made.
///
/// # Errors
/// The character is refused with none of them along.
pub(crate) fn along<T: Copy>(
    things: &[T],
    mut fits: impl FnMut(&[T]) -> Result<(), String>,
) -> Result<Vec<T>, String> {
    let things = &things[..things.len().min(MOST)];
    if !things.is_empty() && fits(things).is_ok() {
        return Ok(things.to_vec());
    }
    fits(&[])?;
    let mut taken = Vec::new();
    // Halves, the first first: those that don't fit are halved again until one alone is left.
    let mut next = vec![things];
    while let Some(some) = next.pop() {
        let before = taken.len();
        // All together were refused already.
        if some.len() < things.len() {
            taken.extend_from_slice(some);
            if fits(&taken).is_ok() {
                continue;
            }
            taken.truncate(before);
        }
        if some.len() > 1 {
            let (one, two) = some.split_at(some.len() / 2);
            next.extend([two, one]);
        }
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the character a month being made is played with)
    use super::*;

    #[test]
    fn a_character_is_ordered_with_its_things_and_known_by_all_that_was_asked() {
        let who = Who {
            level: 80,
            ..Who::default()
        };
        let all = [7, 9].map(|class| Item { class, count: 1 });
        let order = who.order(&all).unwrap();
        assert_eq!((order.level, order.items.len()), (80, 2));
        assert_eq!(order.hash, who.order(&all).unwrap().hash);
        assert_ne!(order.hash, who.order(&all[..1]).unwrap().hash);
        let other = Who {
            kind: "nobody".into(),
            ..who
        };
        assert!(other.order(&[]).unwrap_err().contains("nobody"));
        for kind in kinds() {
            assert!(kind.called(|_| true).is_some_and(|name| !name.is_empty()));
            assert!(Archetype::named(&kind.id).is_some());
        }
        assert!(kinds().iter().any(|k| k.id == Who::default().kind));
    }

    /// A person's own character of the class of mages, which carries bread.
    fn own(goes_on: bool) -> Who {
        let recipe = Recipe {
            level: 80,
            archetype: "war-mage".into(),
            titles: vec![5],
            items: vec![crate::recipe::RecipeItem {
                weenie: "259".into(),
                count: 20,
            }],
            ..Recipe::default()
        };
        Who {
            level: 60,
            things: vec![7],
            own: Some(Arc::new(Own {
                name: "Dara".into(),
                mark: recipe.hash(),
                recipe,
                heritage: 3,
                goes_on,
            })),
            ..Who::default()
        }
    }

    #[test]
    fn an_own_character_is_ordered_by_all_its_recipe_says_and_known_by_that_alone() {
        let who = own(false);
        assert_eq!((who.name(), Who::default().name()), ("Dara", NAME));
        let things = who.along();
        let sums: Vec<_> = things.iter().map(|i| (i.class, i.count)).collect();
        assert_eq!(sums, [(259, 20), (7, 1)]);
        let order = who.order(&things).unwrap();
        assert_eq!((order.level, order.heritage), (60, Some(3)));
        assert_eq!(
            (order.extras.titles.as_slice(), order.items.len()),
            (&[5][..], 2)
        );
        assert!(!order.kit.is_empty() && order.plan.specialized[0] == "WarMagic");
        assert_eq!(order.hash, who.order(&[]).unwrap().hash);
        // The server takes no more than so many, those of its profession among them.
        let many = Who {
            things: (0..200).collect(),
            ..who.clone()
        };
        assert_eq!(
            many.along().len() + order.kit.len(),
            TAKEN.min(MOST + order.kit.len())
        );
    }

    #[test]
    fn an_own_character_that_goes_on_is_the_same_whatever_it_would_be_made_as() {
        let (first, on) = (own(false), own(true));
        let more = |of: &Who| Who {
            things: vec![7, 8],
            level: 61,
            ..of.clone()
        };
        assert!(on.is_still(&first) && more(&on).is_still(&first));
        assert!(!more(&first).is_still(&first));
        let unseen = Who {
            unseen: true,
            ..on.clone()
        };
        assert!(!unseen.is_still(&first) && !on.is_still(&Who::default()));
    }

    #[test]
    fn a_kind_of_player_is_called_by_the_skills_of_its_time() {
        let called = |id: &str, has: &dyn Fn(&str) -> bool| {
            let kind = kinds().into_iter().find(|k| k.id == id).unwrap();
            kind.called(has)
        };
        let new = ["HeavyWeapons", "LightWeapons", "MissileWeapons", "Shield"];
        let early = |s: &str| !new.contains(&s);
        for (id, late, first) in [
            (
                "melee-heavy",
                "Melee (Heavy Weapons)",
                Some("Melee (Sword)"),
            ),
            ("archer", "Archer (Missile Weapons)", Some("Archer (Bow)")),
            ("melee-light", "Melee (Light Weapons)", None),
            ("sword-and-board", "Heavy Weapons and Shield", None),
            ("war-mage", "War Mage", Some("War Mage")),
        ] {
            assert_eq!(called(id, &|_| true).as_deref(), Some(late));
            assert_eq!(called(id, &early).as_deref(), first);
        }
    }

    #[test]
    fn what_a_character_cant_have_along_is_left_and_the_rest_is_taken() {
        // No bigger than ten together, and nothing that is 13.
        let mut asked = 0;
        let mut fits = |some: &[u32]| {
            asked += 1;
            let sum: u32 = some.iter().sum();
            (sum <= 30 && !some.contains(&13))
                .then_some(())
                .ok_or_else(|| "too much".to_owned())
        };
        assert!(along(&[], &mut fits).unwrap().is_empty());
        let none = |_: &[u32]| Err("no such level".to_owned());
        assert_eq!(along(&[], none).unwrap_err(), "no such level");
        assert_eq!(along(&[1, 2, 3], &mut fits).unwrap(), [1, 2, 3]);
        let all = [4, 13, 5, 6, 7, 20, 8];
        assert_eq!(along(&all, &mut fits).unwrap(), [4, 5, 6, 7, 8]);
        assert!(asked < 16, "{asked}");
        assert_eq!(along(&[1], none).unwrap_err(), "no such level");
        let many: Vec<u32> = (0..200).collect();
        assert_eq!(along(&many, |_| Ok(())).unwrap().len(), MOST);
    }
}
