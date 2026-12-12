-- Composed scenes (#472, docs/spec/composed-scenes.md, ADR-0057): a scene
-- Bardo draws from a typed composition, as a clip, in the video's
-- graphics. Nothing here is drawn yet: #503 makes the clips.

-- A scene's composition, kept as stored (never rewritten) while the scene
-- is another kind, and the clip Bardo made for it with what it was made
-- for. Scenes from before have neither and keep their kinds.
ALTER TABLE scene ADD COLUMN composition TEXT
    CHECK (composition IS NULL OR length(CAST(composition AS BLOB)) <= 16384);
ALTER TABLE scene ADD COLUMN composed_file TEXT;
ALTER TABLE scene ADD COLUMN composed_fingerprint TEXT;
ALTER TABLE scene ADD COLUMN composed_aspect TEXT;
ALTER TABLE scene ADD COLUMN composed_length_ns INTEGER
    CHECK (composed_length_ns IS NULL OR composed_length_ns >= 0);

-- How a channel's composed scenes look, and a loose video's: JSON read by
-- the domain (`Graphics`). Empty text reads as the first starting
-- graphics.
ALTER TABLE channel ADD COLUMN graphics TEXT NOT NULL DEFAULT '';
ALTER TABLE video_settings ADD COLUMN graphics TEXT NOT NULL DEFAULT '';

-- The starting graphics, in the catalog's order (`STARTING_GRAPHICS`; a
-- storage test holds these texts to it).
CREATE TEMP TABLE starting_graphics (position INTEGER PRIMARY KEY, graphics TEXT NOT NULL);
INSERT INTO starting_graphics (position, graphics) VALUES
    (0, '{"ground":"#0e1424","ground_end":"#1b2640","ink":"#f4f1ea","accent":"#f2b134","muted":"#9aa3b5","type_pair":"poster","corners":"soft","weight":"regular"}'),
    (1, '{"ground":"#f6f3ec","ink":"#161616","accent":"#c82f2f","muted":"#5c5a55","type_pair":"poster","corners":"square","weight":"regular"}'),
    (2, '{"ground":"#121413","ink":"#e8f0ea","accent":"#3ddc84","muted":"#8c9991","type_pair":"poster","corners":"square","weight":"thin"}'),
    (3, '{"ground":"#2a142e","ground_end":"#451f45","ink":"#fbeee8","accent":"#ff7a5c","muted":"#c4a7bf","type_pair":"poster","corners":"round","weight":"regular"}'),
    (4, '{"ground":"#10261c","ink":"#f3efdf","accent":"#f0a23b","muted":"#9db3a4","type_pair":"poster","corners":"soft","weight":"bold"}'),
    (5, '{"ground":"#efe6d6","ink":"#1f2a2e","accent":"#0f6e75","muted":"#5f6666","type_pair":"poster","corners":"round","weight":"regular"}'),
    (6, '{"ground":"#0a0a0a","ink":"#ffffff","accent":"#ffd600","muted":"#9e9e9e","type_pair":"poster","corners":"square","weight":"bold"}'),
    (7, '{"ground":"#1e2733","ground_end":"#2b3747","ink":"#eef2f6","accent":"#5eb8ff","muted":"#9aa8b8","type_pair":"poster","corners":"soft","weight":"thin"}');

-- Each channel takes the first starting graphics no channel of its
-- profile made before it uses, in the order they were made: the n-th
-- takes the n-th, and past the eighth the first.
UPDATE channel SET graphics = (
    SELECT starting_graphics.graphics FROM starting_graphics
    WHERE starting_graphics.position = (
        SELECT CASE WHEN COUNT(*) < 8 THEN COUNT(*) ELSE 0 END FROM channel AS earlier
        WHERE earlier.profile_id = channel.profile_id
          AND (earlier.created_at < channel.created_at
               OR (earlier.created_at = channel.created_at AND earlier.rowid < channel.rowid))
    )
);

-- A loose video's settings take a new channel's starting graphics: the
-- first its profile's channels leave free.
UPDATE video_settings SET graphics = (
    SELECT starting_graphics.graphics FROM starting_graphics
    WHERE starting_graphics.position = (
        SELECT CASE WHEN COUNT(*) < 8 THEN COUNT(*) ELSE 0 END FROM channel
        WHERE channel.profile_id = (
            SELECT video_project.profile_id FROM video_project
            WHERE video_project.id = video_settings.project_id
        )
    )
);

DROP TABLE starting_graphics;

-- The graphics a video was published or exported with, kept so that a
-- later change to its channel's does not touch it (pinned; written from
-- #504). Goes with its video.
CREATE TABLE pinned_graphics (
    project_id TEXT PRIMARY KEY NOT NULL REFERENCES video_project (id) ON DELETE CASCADE,
    graphics   TEXT NOT NULL
) STRICT, WITHOUT ROWID;
