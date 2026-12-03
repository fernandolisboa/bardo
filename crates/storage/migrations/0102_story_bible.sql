-- A dossier's story bible (#437, docs/spec/dossier.md, ADR-0055 point 11):
-- a fiction person or place saved to the World as a character or a place
-- is linked to it. NULL until it is saved.
--
-- No foreign key, so the column can be added in place, as for
-- scene_cast.character_id: deleting a World item clears it, and a write
-- names only an item that exists.
ALTER TABLE dossier_entry ADD COLUMN world_item_id TEXT;
