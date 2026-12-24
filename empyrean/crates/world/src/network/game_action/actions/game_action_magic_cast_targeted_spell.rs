// Ported from ACE (ACEmulator), AGPL-3.0: Source/ACE.Server/Network/GameAction/Actions/GameActionMagicCastTargetedSpell.cs
//! Port of `Source/ACE.Server/Network/GameAction/Actions/GameActionMagicCastTargetedSpell.cs`.

use dereth_protocol as proto;
use empyrean_net::SessionId;

use crate::network::managers::inbound_message_manager::{session_player, HandlerResult, Payload};
use crate::world_objects::player_magic;
use crate::World;

// ACE: GameActionMagicCastTargetedSpell.Handle
pub fn handle(w: &mut World, message: &mut Payload<'_>, session: SessionId) -> HandlerResult {
    let m = message.decode::<proto::combat::MagicCastTargetedSpell>()?;
    let target_guid = m.target.0;
    let spell_id = m.spell_id;

    let player = session_player(w, session);
    // Not ACE (V-phasing): a phantom, a player of another world shown here, is no object of this
    // world's, so the request is answered as one naming an object the world has none of; then the
    // player whose client holds it is told it is on another world.
    crate::federation::phase::answered(w, player, target_guid, |w| {
        player_magic::handle_action_cast_targeted_spell(w, player, target_guid, spell_id, None);
    });
    Ok(())
}
