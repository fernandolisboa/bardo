-- What a narrator says before a highlight or after it (#715,
-- docs/spec/highlights.md, *The channel's own part*). It belongs to its
-- video, and goes wherever the video goes.
CREATE TABLE narrated_part (
    project_id   TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    place        TEXT NOT NULL CHECK (place IN ('opening', 'closing')),
    profile_id   TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- What the text does: context, question, view.
    kind         TEXT NOT NULL,
    -- What the picture does under it: held, blurred, muted.
    backdrop     TEXT NOT NULL,
    -- Who reads it; NULL for the video's own narrator.
    narrator_id  TEXT REFERENCES persona (id) ON DELETE SET NULL,
    -- Empty until it is written.
    text         TEXT NOT NULL,
    -- Where what it says comes from, JSON.
    basis        TEXT NOT NULL,
    -- Read aloud without the user having looked at it.
    straight_on  INTEGER NOT NULL DEFAULT 0 CHECK (straight_on IN (0, 1)),
    -- The part as it was read, JSON: its file in the video's folder, what
    -- was read, by whom, how long it is and when each word is said. NULL
    -- until it is read.
    read         TEXT,
    PRIMARY KEY (project_id, place)
) STRICT;

CREATE INDEX narrated_part_narrator ON narrated_part (narrator_id);

-- The part a video item of a highlight's cut is, for one that shows the
-- piece under a narrator's words: such an item has `piece` set too.
ALTER TABLE timeline_item ADD COLUMN part TEXT;
-- Which reading of each part the cut took, JSON: [[place, file], …].
ALTER TABLE timeline ADD COLUMN parts TEXT NOT NULL DEFAULT '[]';
