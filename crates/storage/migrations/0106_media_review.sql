-- The media review of a dossier's pool (#441, docs/spec/dossier.md *The
-- media review*, *Warning*, *Look line*).
--
-- What a model with vision wrote about a candidate from its thumbnail:
-- a summary, a look line (which the user may edit), a fit from 0 to 100
-- with its reason, the confirmed entries it illustrates (ids, joined by
-- commas) and its warnings (codes, joined by commas). `reviewed_at` is
-- set exactly when a review is kept; until then every other column is
-- empty and the candidate counts as warned of everything.
ALTER TABLE media_candidate ADD COLUMN reviewed_at INTEGER;
ALTER TABLE media_candidate ADD COLUMN review_model TEXT;
ALTER TABLE media_candidate ADD COLUMN summary TEXT;
ALTER TABLE media_candidate ADD COLUMN look_line TEXT;
ALTER TABLE media_candidate ADD COLUMN fit INTEGER CHECK (fit IS NULL OR fit BETWEEN 0 AND 100);
ALTER TABLE media_candidate ADD COLUMN fit_reason TEXT;
ALTER TABLE media_candidate ADD COLUMN illustrates TEXT;
ALTER TABLE media_candidate ADD COLUMN warnings TEXT;

-- Which model reads the thumbnails (Settings › Dossier): the quick one
-- unless the user picks the main one.
ALTER TABLE user_profile
    ADD COLUMN media_review_model TEXT NOT NULL DEFAULT 'quick';
