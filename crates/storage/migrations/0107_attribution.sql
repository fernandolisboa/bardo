-- Attribution in every post (#442, docs/spec/dossier.md *Originality
-- and disclosure*, ADR-0056 point 7).
--
-- A render keeps what its posts credit: the files of the cut it shows,
-- each once in the order they first appear (names in the project
-- folder, one per line), and the attribution card it ends on, if any: the
-- fingerprint of the block the card shows and how long the card runs. A
-- file rendered before this has none: nothing found or declared could
-- reach a cut then.
ALTER TABLE render ADD COLUMN credited_files TEXT NOT NULL DEFAULT '';
ALTER TABLE render ADD COLUMN card TEXT;
ALTER TABLE render ADD COLUMN card_length_ns INTEGER NOT NULL DEFAULT 0
    CHECK (card_length_ns >= 0);

-- *Credit on screen while it plays*, per found asset or declared import:
-- off unless a row is here.
CREATE TABLE credit_on_screen (
    asset_id   TEXT PRIMARY KEY NOT NULL REFERENCES media_asset (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE
) STRICT;
CREATE INDEX credit_on_screen_project ON credit_on_screen (project_id);

-- The row's project is always its asset's.
CREATE TRIGGER credit_on_screen_same_project BEFORE INSERT ON credit_on_screen
WHEN NEW.project_id IS NOT (SELECT project_id FROM media_asset WHERE id = NEW.asset_id)
BEGIN
    SELECT RAISE(ABORT, 'credit_on_screen project is not its asset''s');
END;
CREATE TRIGGER credit_on_screen_same_project_update BEFORE UPDATE ON credit_on_screen
WHEN NEW.project_id IS NOT (SELECT project_id FROM media_asset WHERE id = NEW.asset_id)
BEGIN
    SELECT RAISE(ABORT, 'credit_on_screen project is not its asset''s');
END;
