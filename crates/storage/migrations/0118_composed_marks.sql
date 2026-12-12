-- Composed scenes by hand (#473, docs/spec/composed-scenes.md § *What
-- travels*): what a version's copy of a composed scene asks the user to
-- look at until its form is saved. Bit 1: its texts are in the source's
-- language (*Text in the source language*); bit 2: its cues moved to the
-- version's words (*Check the cues*). Scenes from before ask nothing.
ALTER TABLE scene ADD COLUMN composed_marks INTEGER NOT NULL DEFAULT 0
    CHECK (composed_marks BETWEEN 0 AND 3);
