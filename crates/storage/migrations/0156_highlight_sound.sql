-- A highlight's sound (#714, docs/spec/highlights.md, *Sound*).

-- The voices made for a piece: cleaned, or in a narrator's voice. The piece
-- plays the file its own row names, one of these or the one it was cut
-- with, which stays.
CREATE TABLE piece_voice (
    id         TEXT PRIMARY KEY NOT NULL,
    piece_id   TEXT NOT NULL REFERENCES highlight_piece (id) ON DELETE CASCADE,
    -- What was asked, JSON: the one speaker it is for, if one, and the
    -- narrator it becomes, if any.
    asked      TEXT NOT NULL,
    -- In the video's folder.
    file       TEXT NOT NULL,
    model      TEXT NOT NULL,
    -- What of the piece was looked at for it, in its own time, JSON:
    -- [[start_ns, end_ns], …].
    covered    TEXT NOT NULL,
    -- Unix time in milliseconds.
    made_at    INTEGER NOT NULL
) STRICT;

CREATE INDEX piece_voice_piece ON piece_voice (piece_id, made_at);

-- Music kept to lay under highlights, imported or composed, the profile's
-- own. The sound is here with the rest, so every backup has it.
CREATE TABLE soundtrack (
    id           TEXT PRIMARY KEY NOT NULL,
    profile_id   TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    -- The ending of its file's name.
    extension    TEXT NOT NULL,
    duration_ns  INTEGER NOT NULL CHECK (duration_ns > 0),
    -- Who composed it, from what, how long it was asked for and what the
    -- provider wrote beside it; NULL for an imported one.
    provider     TEXT,
    model        TEXT,
    prompt       TEXT,
    asked_ms     INTEGER,
    structure    TEXT,
    -- Unix times in milliseconds.
    heard_at     INTEGER,
    added_at     INTEGER NOT NULL,
    audio        BLOB NOT NULL,
    CHECK ((provider IS NULL) = (model IS NULL)),
    CHECK ((provider IS NULL) = (prompt IS NULL)),
    CHECK ((provider IS NULL) = (asked_ms IS NULL))
) STRICT;

CREATE INDEX soundtrack_profile ON soundtrack (profile_id, added_at);

-- What the making of a highlight's video does to its voice, JSON as above;
-- NULL leaves it as filmed.
ALTER TABLE highlight_video ADD COLUMN voice TEXT;
-- The soundtrack under it, and the video's own copy of it among its media,
-- once it has it.
ALTER TABLE highlight_video ADD COLUMN soundtrack_id TEXT
    REFERENCES soundtrack (id) ON DELETE SET NULL;
ALTER TABLE highlight_video ADD COLUMN soundtrack_file TEXT;
