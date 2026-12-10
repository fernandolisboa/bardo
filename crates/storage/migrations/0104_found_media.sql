-- Licences, found media and declared imports (#439, docs/spec/dossier.md,
-- ADR-0056 points 5, 6 and 8).
--
-- Whether media under a ShareAlike licence are offered: off until the user
-- turns it on in Settings › Dossier.
ALTER TABLE user_profile
    ADD COLUMN allow_share_alike INTEGER NOT NULL DEFAULT 0
        CHECK (allow_share_alike IN (0, 1));

-- A media asset can now be a still picture (found, or a declared import),
-- which has no length, and can come from a media bank (`found`). SQLite
-- cannot change a CHECK in place, so the table is rebuilt (as in 0055).
CREATE TABLE media_asset_new (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    profile_id  TEXT NOT NULL REFERENCES user_profile (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL CHECK (kind IN ('audio', 'video', 'picture')),
    source      TEXT NOT NULL
        CHECK (source IN ('imported', 'generated', 'performed', 'found')),
    file        TEXT NOT NULL,
    name        TEXT NOT NULL,
    duration_ns INTEGER NOT NULL
        CHECK (duration_ns > 0 OR (kind = 'picture' AND duration_ns = 0)),
    width       INTEGER CHECK (width > 0),
    height      INTEGER CHECK (height > 0),
    -- Unix time in milliseconds.
    imported_at INTEGER NOT NULL,
    CHECK ((kind IN ('video', 'picture')) = (width IS NOT NULL)),
    CHECK ((width IS NULL) = (height IS NULL)),
    UNIQUE (project_id, file)
) STRICT;

INSERT INTO media_asset_new
    (id, project_id, profile_id, kind, source, file, name, duration_ns, width, height,
     imported_at)
SELECT id, project_id, profile_id, kind, source, file, name, duration_ns, width, height,
    imported_at
FROM media_asset;

DROP TABLE media_asset;

ALTER TABLE media_asset_new RENAME TO media_asset;

CREATE INDEX media_asset_project ON media_asset (project_id, imported_at);

-- What Bardo keeps about a found asset, made when it is downloaded and
-- never changed (no row is ever updated). It goes with its asset; a
-- derived clip that links to it keeps it, so removing a found asset that
-- one was made from fails, while deleting the video removes both.
CREATE TABLE licence_record (
    id            TEXT PRIMARY KEY NOT NULL,
    project_id    TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    asset_id      TEXT NOT NULL UNIQUE REFERENCES media_asset (id) ON DELETE CASCADE,
    -- A built-in bank's code or a custom bank's name.
    bank          TEXT NOT NULL,
    result_id     TEXT NOT NULL,
    page          TEXT NOT NULL,
    -- The bank's licence metadata, as it came.
    raw_licence   TEXT NOT NULL,
    title         TEXT NOT NULL,
    author        TEXT NOT NULL,
    author_page   TEXT,
    -- Bardo's licence code it is used under.
    licence       TEXT NOT NULL,
    -- Every licence code the result stated that Bardo knows, `licence`
    -- first, joined by commas.
    stated        TEXT NOT NULL,
    -- For a custom bank: the description's name and version that mapped
    -- the licence, and the raw value it read. All three or none.
    mapped_by     TEXT,
    mapped_version TEXT,
    mapped_value  TEXT,
    credit_line   TEXT NOT NULL,
    -- The licence's condition codes when downloaded, joined by commas.
    conditions    TEXT NOT NULL,
    -- Unix time in milliseconds.
    found_at      INTEGER NOT NULL,
    downloaded_at INTEGER NOT NULL,
    size          INTEGER NOT NULL CHECK (size >= 0),
    -- SHA-256 of the file, in lowercase hex.
    checksum      TEXT NOT NULL CHECK (length(checksum) = 64),
    CHECK ((mapped_by IS NULL) = (mapped_version IS NULL)),
    CHECK ((mapped_by IS NULL) = (mapped_value IS NULL))
) STRICT;

CREATE INDEX licence_record_project ON licence_record (project_id);

-- A declared import's declaration: the basis the user declared for a file
-- with what it needs (an address, who granted the permission, or what it
-- is), a credit line and a notice, with when it was confirmed. A file with
-- none is the user's own.
CREATE TABLE declared_import (
    asset_id    TEXT PRIMARY KEY NOT NULL REFERENCES media_asset (id) ON DELETE CASCADE,
    project_id  TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    basis       TEXT NOT NULL
        CHECK (basis IN ('publisher-rules', 'press-kit', 'permission', 'my-own', 'other')),
    detail      TEXT NOT NULL,
    credit_line TEXT NOT NULL,
    notice      TEXT NOT NULL,
    -- Unix time in milliseconds.
    declared_at INTEGER NOT NULL
) STRICT;

CREATE INDEX declared_import_project ON declared_import (project_id);

-- A derived clip (a bridge or a follow-on clip a video model made from a
-- found frame), named by its file in the project folder, linked to each
-- licence record it came from.
CREATE TABLE derived_clip (
    project_id TEXT NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    clip_file  TEXT NOT NULL,
    record_id  TEXT NOT NULL REFERENCES licence_record (id),
    PRIMARY KEY (project_id, clip_file, record_id)
) STRICT, WITHOUT ROWID;
