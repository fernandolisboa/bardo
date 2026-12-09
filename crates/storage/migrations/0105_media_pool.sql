-- Media banks and a dossier's media pool (#440, docs/spec/dossier.md
-- *Media banks*, *Searching*, *Choosing*, ADR-0056 points 1, 3 and 4).
--
-- A candidate is a picture or a stretch of footage a media bank offered for
-- a video's dossier: waiting until the user approves or rejects it. A
-- rejected one stays, so a later search does not bring it back. An approved
-- one's download makes a found asset (with its licence record, 0104); the
-- candidate points at it, and forgets it if the asset is removed.
CREATE TABLE media_candidate (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    -- A built-in bank's code.
    bank        TEXT NOT NULL,
    result_id   TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('picture', 'footage')),
    page        TEXT NOT NULL,
    file        TEXT NOT NULL,
    thumbnail   TEXT NOT NULL,
    preview     TEXT,
    title       TEXT NOT NULL,
    author      TEXT NOT NULL,
    author_page TEXT,
    width       INTEGER CHECK (width > 0),
    height      INTEGER CHECK (height > 0),
    seconds     REAL CHECK (seconds > 0),
    -- Bardo's licence code it would be used under.
    licence     TEXT NOT NULL,
    -- Every licence code it stated that Bardo knows, `licence` first,
    -- joined by commas.
    stated      TEXT NOT NULL,
    -- The bank's licence metadata, as it came.
    raw_licence TEXT NOT NULL,
    -- Restrictions its bank states, one a line (cleaned text holds no
    -- line break).
    restrictions TEXT NOT NULL DEFAULT '',
    -- The media term it was found with.
    term        TEXT NOT NULL,
    state       TEXT NOT NULL CHECK (state IN ('waiting', 'approved', 'rejected')),
    -- Unix time in milliseconds.
    found_at    INTEGER NOT NULL,
    asset_id    TEXT REFERENCES media_asset (id) ON DELETE SET NULL,
    CHECK (asset_id IS NULL OR state = 'approved')
) STRICT;

CREATE INDEX media_candidate_project ON media_candidate (project_id, found_at);

-- What the last search of a video's pool found and left out, and which
-- banks could not answer (`bank:why` pairs, joined by commas).
CREATE TABLE media_search_tally (
    project_id       TEXT PRIMARY KEY NOT NULL
        REFERENCES video_project (id) ON DELETE CASCADE,
    added            INTEGER NOT NULL CHECK (added >= 0),
    left_licence     INTEGER NOT NULL CHECK (left_licence >= 0),
    left_networks    INTEGER NOT NULL CHECK (left_networks >= 0),
    left_hosts       INTEGER NOT NULL CHECK (left_hosts >= 0),
    left_known       INTEGER NOT NULL CHECK (left_known >= 0),
    failed           TEXT NOT NULL,
    -- Unix time in milliseconds.
    finished_at      INTEGER NOT NULL
) STRICT;

-- Which media banks a profile switched on or off (Settings › Media
-- banks). A bank with no row has its default: on for the banks that need
-- no key, off for the others.
CREATE TABLE media_bank_switch (
    profile_id TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    bank       TEXT NOT NULL,
    enabled    INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    PRIMARY KEY (profile_id, bank)
) STRICT;
