-- Making highlights in a batch (#711, docs/spec/highlights.md, *Making
-- highlights* and *Options*).

-- What the first cut of a highlight's video is made with: how it fills a
-- 9:16 frame ('follow', 'blur' or 'middle') and whether it shows captions.
-- The videos there are were made so.
ALTER TABLE highlight_video ADD COLUMN frame TEXT NOT NULL DEFAULT 'follow';
ALTER TABLE highlight_video ADD COLUMN captions INTEGER NOT NULL DEFAULT 1
    CHECK (captions IN (0, 1));

-- What a batch remembers of each of its videos. Its steps are the video's
-- own jobs, so nothing here says which was started.
CREATE TABLE highlight_making (
    project_id  TEXT PRIMARY KEY NOT NULL
                REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id  TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- How far it goes: 'edit', 'render' or 'posts'.
    goal        TEXT NOT NULL,
    -- The transcription provider that hears first what nobody read of it, as
    -- the user agreed; NULL when it goes on without.
    hear        TEXT,
    -- 1 when the user saw the estimate go past a budget and went on.
    over_budget INTEGER NOT NULL CHECK (over_budget IN (0, 1)),
    -- 'going', 'halted' (with the reason, JSON) or 'reached'.
    state       TEXT NOT NULL,
    halt        TEXT,
    -- The networks a quality gate left without a file, JSON.
    left_out    TEXT NOT NULL DEFAULT '[]',
    -- The job that failed or was stopped before the user asked to try again,
    -- which no longer counts.
    past_job    TEXT,
    -- 1 until somebody watches it to the end, or clears the mark.
    to_watch    INTEGER NOT NULL CHECK (to_watch IN (0, 1)),
    -- Milliseconds since 1970.
    asked_at    INTEGER NOT NULL
) STRICT;

CREATE INDEX highlight_making_going ON highlight_making (profile_id, asked_at)
    WHERE state = 'going';

-- The options the last batch of a channel used, or of *No project* where
-- there is no channel. JSON, as in the settings file.
CREATE TABLE highlight_last_options (
    profile_id TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    channel_id TEXT REFERENCES channel (id) ON DELETE CASCADE,
    options    TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX highlight_last_options_of
    ON highlight_last_options (profile_id, COALESCE(channel_id, ''));

-- Options saved under a name, for any source.
CREATE TABLE highlight_option_set (
    id         TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    name       TEXT NOT NULL COLLATE NOCASE CHECK (name <> ''),
    options    TEXT NOT NULL,
    UNIQUE (profile_id, name)
) STRICT;
