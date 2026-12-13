//! The game's shortcut bar as a plugin reads it (`toolbar`): what each slot holds, from the
//! character's own record of its shortcuts, the one the bar draws from. A slot is numbered from 1,
//! as `character.set_shortcut` numbers it.

use dereth_client_runtime::frame_hook::HookFrame;
use dereth_plugin_api::Value;

/// What one slot holds, as the bar keeps it: its number from 1, the object, and the spell a
/// shortcut of a spell names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub slot: usize,
    pub object: u32,
    pub spell: u32,
}

/// The slots that hold something, in slot order; `None` before the character is in the world.
#[must_use]
pub fn seen(frame: &HookFrame<'_>) -> Option<Vec<Held>> {
    frame.world.player?;
    Some(
        frame
            .world
            .player_system
            .shortcuts
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let s = (*s)?;
                (s.object_id.0 != 0 || s.spell_id != 0).then_some(Held {
                    slot: i + 1,
                    object: s.object_id.0,
                    spell: s.spell_id,
                })
            })
            .collect(),
    )
}

/// The slots as a plugin reads them: each with its `slot`, `kind`, the `item` or the `spell`, and
/// the object's `name` and `icon`.
#[must_use]
pub fn slots(frame: &HookFrame<'_>, held: &[Held]) -> Value {
    Value::List(
        held.iter()
            .map(|h| {
                let item = (h.object != 0).then_some(h.object);
                let id = dereth_primitives::ObjectId(h.object);
                let name = item.and_then(|_| frame.world.weenie(id).map(|w| w.pwd.name.clone()));
                let icon = item.and_then(|_| frame.view.icon(id)).map(|d| d.0);
                Value::map()
                    .with("slot", i64::try_from(h.slot).unwrap_or(i64::MAX))
                    .with("kind", if item.is_some() { "item" } else { "spell" })
                    .with("item", item)
                    .with("spell", (item.is_none() && h.spell != 0).then_some(h.spell))
                    .with("name", name)
                    .with("icon", icon)
            })
            .collect(),
    )
}

/// `toolbar.get`'s answer: `{ slots }`, or nil before the character is in the world.
#[must_use]
pub fn get(frame: &HookFrame<'_>) -> Value {
    seen(frame).map_or(Value::Nil, |held| {
        Value::map().with("slots", slots(frame, &held))
    })
}
