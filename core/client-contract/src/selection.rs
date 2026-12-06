//! What selecting something asks the server about it: a creature it would attack, another player
//! and somebody's pet are asked for their health, something of the player's own for its mana, and
//! the last asked is told to stop when the selection moves on. Every interface's selection asks
//! this way, the read-out of an interface with no screen included.

use dereth_primitives::ObjectId;

use crate::view::SelectionQueryFacts;
use crate::UiRequest;

/// The health and mana queries selecting an object starts. The mana-active latch is set by a
/// received mana fraction, whereas health becomes active when its query is sent.
#[derive(Debug, Default)]
pub struct SelectionQueries {
    selected: Option<ObjectId>,
    health_active: bool,
    mana_active: bool,
    /// The world's rules ask any selected object that is not a creature or a player for its
    /// mana, not only an item the player owns.
    pub any_mana: bool,
}
impl SelectionQueries {
    /// The requests a selection of `selected` (with what the client knows of it, `facts`, and the
    /// selected-object meters it shows, health and mana) raises: none while it stays the same.
    #[must_use]
    pub fn update(
        &mut self,
        selected: Option<ObjectId>,
        facts: Option<SelectionQueryFacts>,
        meters: (Option<f32>, Option<f32>),
    ) -> Vec<UiRequest> {
        self.mana_active |= meters.1.is_some();
        if self.selected == selected {
            return vec![];
        }
        self.selected = selected;
        // A creature it would attack, another player and somebody's pet are asked about their life.
        let health = selected
            .filter(|_| facts.is_some_and(|f| f.attackable || f.is_player || f.has_pet_owner));
        let any_mana = self.any_mana;
        let mana = selected.filter(|_| {
            facts.is_some_and(|f| {
                f.owned_by_player || (any_mana && !f.attackable && !f.is_player && !f.has_pet_owner)
            })
        });
        let mut out = vec![];
        if self.health_active || health.is_some() {
            out.push(UiRequest::QueryHealth(health.unwrap_or(ObjectId(0))));
        }
        self.health_active = health.is_some();
        if self.mana_active || mana.is_some() {
            out.push(UiRequest::QueryItemMana(mana.unwrap_or(ObjectId(0))));
        }
        if mana.is_none() {
            self.mana_active = false;
        }
        out
    }
}
