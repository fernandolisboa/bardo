-- Highlights (#707, ADR-0065): stretches of a source video worth a video
-- of their own, suggested by Bardo or marked by the user. Codes and limits
-- are checked by the domain.
CREATE TABLE highlight (
    id                      TEXT PRIMARY KEY NOT NULL,
    source_id               TEXT NOT NULL REFERENCES source_video (id) ON DELETE CASCADE,
    -- From the start of the source's file.
    start_ms                INTEGER NOT NULL,
    end_ms                  INTEGER NOT NULL,
    title                   TEXT NOT NULL,
    -- The line that opens it on screen; empty for none.
    opening                 TEXT NOT NULL,
    -- Where its strongest sentence is said.
    strongest_start_ms      INTEGER,
    strongest_end_ms        INTEGER,
    -- A highlight kind's code; NULL for one the user marked.
    kind                    TEXT,
    reason                  TEXT NOT NULL,
    -- 'suggested' or 'marked'.
    origin                  TEXT NOT NULL,
    -- 'suggested', 'kept' or 'discarded'.
    state                   TEXT NOT NULL,
    -- 1 once the user changed its ends or its words: finding again leaves
    -- it alone.
    edited                  INTEGER NOT NULL,
    -- The ranking: 0 to 100 scores with their confidence, all NULL until
    -- the decision engine answers; the fit stays NULL with no channel.
    stands_alone_score      INTEGER CHECK (stands_alone_score BETWEEN 0 AND 100),
    stands_alone_confidence REAL,
    hook_score              INTEGER CHECK (hook_score BETWEEN 0 AND 100),
    hook_confidence         REAL,
    payoff_score            INTEGER CHECK (payoff_score BETWEEN 0 AND 100),
    payoff_confidence       REAL,
    fit_score               INTEGER CHECK (fit_score BETWEEN 0 AND 100),
    fit_confidence          REAL,
    ranked_by               TEXT,
    ranked_at               INTEGER,
    -- The job that found it, so a resumed job does not ask twice.
    found_by                TEXT,
    -- Unix times in milliseconds.
    created_at              INTEGER NOT NULL,
    updated_at              INTEGER NOT NULL,
    CHECK (start_ms < end_ms),
    CHECK ((strongest_start_ms IS NULL) = (strongest_end_ms IS NULL))
) STRICT;

CREATE INDEX highlight_source ON highlight (source_id, state);

-- The times are the file's: they mean nothing in another one.
CREATE TRIGGER source_video_replaced_highlights AFTER UPDATE OF fingerprint ON source_video
WHEN NEW.fingerprint <> OLD.fingerprint
BEGIN
    DELETE FROM highlight WHERE source_id = NEW.id;
END;
