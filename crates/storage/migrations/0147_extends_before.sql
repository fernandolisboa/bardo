-- Follow-on clips that extend the clip before (#494, docs/spec/dossier.md
-- *Follow-on clips*, ADR-0056 point 8).
--
-- *and continue its clip*, under *Start from the previous scene*:
-- with a model that extends clips, the next clip goes on from the end of
-- the clip before, motion and all, instead of from its last frame. Off
-- unless the user turns it on: it may cost more, since the provider may
-- bill the part handed over too.
ALTER TABLE scene ADD COLUMN extends_before INTEGER NOT NULL DEFAULT 0
    CHECK (extends_before IN (0, 1));
