//! The places of the world the player is in, learned as they play ([`crate::travel::Travel`]
//! keeps them per world): each frame, the objects in the world not yet looked at, the portals
//! the player used, the house profile the server last told of, and where the body stands.

use super::*;
use dereth_primitives::ObjectId;

impl<S: Shell> App<S> {
    /// This frame's learning of the world's places.
    pub(super) fn places_use_time(&mut self) {
        let Some(world) = self.travel_world() else {
            return;
        };
        self.travel.note_world(&world);
        if self.playable_at.is_none() {
            return;
        }
        let Some(character) = self.world.as_ref().and_then(|w| w.character.as_ref()) else {
            return;
        };
        let model = &self.objects.world;
        let at_of = |id: ObjectId| {
            character
                .world
                .by_object_id(id)
                .and_then(|h| character.world.get(h))
                .map(|o| o.position)
        };
        let frame = crate::travel::PlacesFrame {
            model,
            at_of: &at_of,
            sent: &self.interaction.last_sent,
            body: character.position(),
            portal_space: self.teleport.teleport_in_progress(),
            now: self.timer.cur_time,
        };
        self.travel
            .learn_places(&frame, &mut self.places_house_notices);
    }
}
