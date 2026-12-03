-- Researching a dossier (#436, docs/spec/dossier.md, ADR-0055): the
-- questions later passes research and the media terms the media banks
-- will be asked for, written by a run's planning call and edited by the
-- user; and how far a research goes, a profile setting a channel may
-- override.

-- One question of a dossier, in the order later passes take them. `done`
-- once a pass researched it.
CREATE TABLE dossier_question (
    video_project_id TEXT NOT NULL
        REFERENCES dossier (video_project_id) ON DELETE CASCADE,
    position         INTEGER NOT NULL,
    text             TEXT NOT NULL,
    done             INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0, 1)),
    PRIMARY KEY (video_project_id, position)
) STRICT;

-- One media term of a dossier: a short search term in English, with what
-- it should show.
CREATE TABLE dossier_media_term (
    video_project_id TEXT NOT NULL
        REFERENCES dossier (video_project_id) ON DELETE CASCADE,
    position         INTEGER NOT NULL,
    term             TEXT NOT NULL,
    shows            TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (video_project_id, position)
) STRICT;

-- The default research depth: quick, full or exhaustive.
ALTER TABLE user_profile ADD COLUMN research_depth TEXT NOT NULL DEFAULT 'full';

-- A channel's own research depth; NULL follows the profile's.
ALTER TABLE channel ADD COLUMN research_depth TEXT;
