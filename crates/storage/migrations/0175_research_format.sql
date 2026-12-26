-- Niche research per video format (#857): which lengths of upload a result
-- measured, 'short' or 'long' (VideoFormat), or 'any' for a result from
-- before research told them apart. The format is part of what a result is
-- kept by, and SQLite cannot change a UNIQUE in place, so the table is made
-- again under the same ids: its uploads still refer to them.
CREATE TABLE niche_research_new (
    id            INTEGER PRIMARY KEY,
    profile_id    TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- Niche::key, the cache identity; `niche` keeps the label as typed.
    niche_key     TEXT NOT NULL,
    niche         TEXT NOT NULL,
    country       TEXT NOT NULL,
    language      TEXT NOT NULL,
    format        TEXT NOT NULL DEFAULT 'any' CHECK (format IN ('any', 'short', 'long')),
    -- Unix time in milliseconds.
    fetched_at    INTEGER NOT NULL,
    upload_volume INTEGER NOT NULL CHECK (upload_volume >= 0),
    UNIQUE (profile_id, niche_key, country, language, format)
) STRICT;

INSERT INTO niche_research_new
    (id, profile_id, niche_key, niche, country, language, fetched_at, upload_volume)
SELECT id, profile_id, niche_key, niche, country, language, fetched_at, upload_volume
FROM niche_research;

DROP TABLE niche_research;
ALTER TABLE niche_research_new RENAME TO niche_research;
