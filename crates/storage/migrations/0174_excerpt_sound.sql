-- The own sound of excerpts for commentary (#752, docs/spec/dossier.md
-- *Its own sound*).
--
-- Whether an excerpt plays its sound, and its level beside the others', in
-- tenths of a decibel. An excerpt from before this played none.
ALTER TABLE commentary_excerpt ADD COLUMN sound INTEGER NOT NULL DEFAULT 0;
ALTER TABLE commentary_excerpt ADD COLUMN sound_gain_tenths INTEGER NOT NULL DEFAULT 0;

-- The same of the clip that plays it: an excerpt's clips all say the same.
ALTER TABLE timeline_item ADD COLUMN excerpt_sound INTEGER NOT NULL DEFAULT 0;
ALTER TABLE timeline_item ADD COLUMN excerpt_gain_tenths INTEGER NOT NULL DEFAULT 0;

-- Every excerpt's sound in the mix, and in the mix a localized version
-- starts from.
ALTER TABLE timeline ADD COLUMN excerpts_muted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE timeline ADD COLUMN excerpts_gain_tenths INTEGER NOT NULL DEFAULT 0;
ALTER TABLE localization ADD COLUMN excerpts_muted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE localization ADD COLUMN excerpts_gain_tenths INTEGER NOT NULL DEFAULT 0;
