-- Source videos (#705, ADR-0065): the long videos the user brings to take
-- highlights from. The file is never copied; Bardo keeps where it is and
-- what identifies it. In a project's package the row travels with no path
-- and the file is asked for where it is opened.
CREATE TABLE source_video (
    id               TEXT PRIMARY KEY NOT NULL,
    profile_id       TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    -- NULL: it was added with no project open.
    owner_project_id TEXT REFERENCES project (id) ON DELETE CASCADE,
    -- The channel its highlights are for; NULL until one is chosen, and
    -- always with no project.
    channel_id       TEXT REFERENCES channel (id) ON DELETE SET NULL,
    -- NULL when it came in a package: not on this computer yet.
    path             TEXT,
    file_name        TEXT NOT NULL,
    size_bytes       INTEGER NOT NULL,
    -- From the size and samples of the file.
    fingerprint      TEXT NOT NULL,
    length_ms        INTEGER NOT NULL,
    width            INTEGER NOT NULL,
    height           INTEGER NOT NULL,
    -- Frames per second, as a fraction.
    rate_num         INTEGER NOT NULL,
    rate_den         INTEGER NOT NULL,
    video_codec      TEXT NOT NULL,
    audio_codec      TEXT NOT NULL,
    sample_rate      INTEGER NOT NULL,
    audio_channels   INTEGER NOT NULL,
    -- What the file's own tags say, kept so the credit can fall back to
    -- them when the link changes and the file is away.
    tag_author       TEXT,
    tag_title        TEXT,
    tag_address      TEXT,
    -- The part that is read; NULL reads all of it.
    range_start_ms   INTEGER,
    range_end_ms     INTEGER,
    -- The original's address, as Bardo rebuilt it.
    link             TEXT,
    -- The credit; each origin is link, file, said or typed. An empty text
    -- is one the user cleared.
    author           TEXT,
    author_origin    TEXT,
    title            TEXT,
    title_origin     TEXT,
    address          TEXT,
    address_origin   TEXT,
    -- Unix times in milliseconds.
    added_at         INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    CHECK ((range_start_ms IS NULL) = (range_end_ms IS NULL))
) STRICT;

CREATE INDEX source_video_owner ON source_video (profile_id, owner_project_id, added_at);
CREATE INDEX source_video_project ON source_video (owner_project_id)
    WHERE owner_project_id IS NOT NULL;
CREATE INDEX source_video_channel ON source_video (channel_id) WHERE channel_id IS NOT NULL;
