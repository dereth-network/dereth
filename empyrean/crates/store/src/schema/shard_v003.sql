-- Not ACE's. empyrean-store shard schema, version 3.
--
-- A world of layers says, in a layer's migrations.toml, what becomes of the things characters hold
-- that the layer removes or renames, and its pack carries every layer's. A character records the
-- last of those layers it has had applied. NULL is none recorded, as for every character before this
-- version: its next login applies every migration the world's pack carries to what it holds.

ALTER TABLE "character" ADD COLUMN world_Migrated TEXT;
