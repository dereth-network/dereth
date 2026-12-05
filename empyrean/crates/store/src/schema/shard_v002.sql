-- Not ACE's (V550). empyrean-store shard schema, version 2.
--
-- A server writes every property's default into the shard the first time it starts, so a shard an
-- older release started holds `player_own_position_heartbeat` = false, that release's default, and
-- the stored value wins over the new default (on). Without the heartbeat a retail client stops its
-- player after running 50 m. A stored false is turned on, and the old default's description is
-- replaced by the current one; a stored true, an operator's own description and a shard that never
-- stored the key are left as they are.

UPDATE config_properties_boolean
   SET value = 1
 WHERE "key" = 'player_own_position_heartbeat' AND value = 0;

UPDATE config_properties_boolean
   SET description = 'With player_server_movement on, a moving player is also sent the server''s position of itself every half second, as retail''s server sent it. A retail client stops its player after 50 m of travel (20 m indoors) without one, so if FALSE, a retail client stops after running 50 m.'
 WHERE "key" = 'player_own_position_heartbeat'
   AND description = 'With player_server_movement on, a moving player is also sent the server''s position of itself every half second, as retail''s server sent it. The client only uses it to limit how far it moves before the next one.';
