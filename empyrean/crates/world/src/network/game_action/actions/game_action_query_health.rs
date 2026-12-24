// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Server/Network/GameAction/Actions/GameActionQueryHealth.cs
//! Port of `Source/ACE.Server/Network/GameAction/Actions/GameActionQueryHealth.cs`.

use dereth_protocol as proto;
use empyrean_net::SessionId;

use crate::network::managers::inbound_message_manager::{session_player, HandlerResult, Payload};
use crate::world_objects::player;
use crate::World;

// ACE: GameActionQueryHealth.Handle
pub fn handle(w: &mut World, message: &mut Payload<'_>, session: SessionId) -> HandlerResult {
    let m = message.decode::<proto::combat::CombatQueryHealth>()?;
    let object_guid = m.target.0;

    let player = session_player(w, session);
    // Not ACE (V-phasing): a phantom, a player of another world shown here, lets go of the target
    // selected before, as ACE does for any id it has no creature for, and is answered as a player
    // at full health.
    if crate::federation::phase::health(w, player, object_guid) {
        return Ok(());
    }
    player::handle_action_query_health(w, player, object_guid);
    Ok(())
}
