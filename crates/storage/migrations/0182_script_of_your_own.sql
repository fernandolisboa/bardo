-- A script the user wrote (#983) comes from no generation: its source may be
-- absent. SQLite cannot drop a NOT NULL, so the table is made again with
-- every row as it was.
CREATE TABLE script_new (
    project_id            TEXT PRIMARY KEY NOT NULL
                          REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id            TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    text                  TEXT NOT NULL,
    -- The generation the text came from; NULL when the user wrote it.
    source_generation_id  TEXT REFERENCES generation (id),
    -- A generated script waiting for review.
    pending_generation_id TEXT REFERENCES generation (id),
    -- Unix time in milliseconds: when the text last changed.
    updated_at            INTEGER NOT NULL
) STRICT;

INSERT INTO script_new
    (project_id, profile_id, text, source_generation_id, pending_generation_id, updated_at)
SELECT project_id, profile_id, text, source_generation_id, pending_generation_id, updated_at
FROM script;

DROP TABLE script;
ALTER TABLE script_new RENAME TO script;
